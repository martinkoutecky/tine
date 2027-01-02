//! Each day begins with its template once (06, N14), over the real store in the simulated world.
use authority::{
    Add, Closed, CreatePage, Cursor, Delete, Expects, Given, MayChange, Message, News, OfCore, PageId, Sender, Spot,
    Told, Type, UndoWhich, What, Who, Wish,
};
use page::{Day, Moment};
use rules::Stamps;
use sim_world::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;

mod world;

const TODAY: &str = "/graph/journals/2026_03_02.md";
const YESTERDAY: &str = "/graph/journals/2026_03_01.md";
const TOMORROW: &str = "/graph/journals/2026_03_03.md";
const CONFIG: &str = "/graph/logseq/config.edn";
const TEMPLATES: &str = "/graph/pages/Templates.md";
const TEMPLATE: &str =
    "- Day\n  template:: Daily\n  template-including-parent:: false\n\t- Morning of <% today %>\n\t\t- weigh in\n";
const BEGUN: &str = "- Morning of [[Mar 2nd, 2026]]\n\t- weigh in\n";
const SECOND: Duration = Duration::from_secs(1);

/// What is remembered of the days while Tine is closed.
type Begun = Rc<RefCell<Vec<Day>>>;

fn has_files(env: &Env, today: Option<&str>) {
    env.mount("/graph", Settings::ext4()).unwrap();
    env.put(CONFIG, "{:default-templates {:journals \"daily\"}}\n");
    env.put(TEMPLATES, TEMPLATE);
    today.into_iter().for_each(|text| env.put(TODAY, text));
}

fn opens(env: &Env, begun: &Begun) -> Option<Tine> {
    let mut tine = Tine::open(env)?;
    tine.takes(Message::Begun(begun.borrow().clone()));
    Some(tine)
}

fn closes(mut tine: Tine, begun: &Begun) {
    tine.takes(Message::Close { patience: std::time::Duration::from_secs(3600) });
    tine.until(|t| t.closed.is_some());
    assert_eq!(tine.closed, Some(Closed::Saved));
    remembers(&tine, begun);
    let env = tine.env.clone();
    drop(tine);
    env.sleep(SECOND); // the store lets go of the graph in a thread of its own
}
fn remembers(tine: &Tine, begun: &Begun) {
    tine.begun.last().into_iter().for_each(|days| *begun.borrow_mut() = days.clone());
}

/// Each life of Tine on the same graph, one after the other.
fn lives(prepare: fn(&Env), lives: Vec<fn(&mut Tine)>) {
    let run = |sim: &mut Sim| {
        prepare(&sim.env());
        sim.record();
        let lives = lives.clone();
        sim.program("tine", move |env| {
            let begun = Begun::default();
            for life in &lives {
                let mut tine = opens(env, &begun).unwrap();
                life(&mut tine);
                closes(tine, &begun);
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

struct Window {
    me: Sender,
    stamps: Stamps,
    number: u64,
}

impl Window {
    fn of(tine: &mut Tine) -> Self {
        let hello = tine.authority.connect();
        tine.takes(Message::PageOf { sender: hello.sender, name: "Mar 1st, 2026".into() }); // it shows something
        Window { me: hello.sender, stamps: Stamps::of(hello.writer), number: 0 }
    }
    fn wishes(&mut self, tine: &mut Tine, what: What) {
        let given = Given {
            time: world::time(&tine.env).moment,
            stamps: self.stamps.take(1 << 16),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish = Wish {
            what,
            given,
            from: Who::Me,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        self.number += 1;
        tine.takes(Message::Submit { sender: self.me, number: self.number, wish });
    }
    /// In the empty row of a day without a block.
    fn types(&mut self, tine: &mut Tine, name: &str, text: &str) {
        let page = page_named(tine, self.me, name);
        let spot = Spot { page, block: self.stamps.block(), behind: None };
        self.wishes(tine, What::Type(Type { spot, text: text.into(), instead_of: None }));
    }
    fn shows(&mut self, tine: &mut Tine, name: &str) {
        let pages = vec![page_named(tine, self.me, name)];
        tine.takes(Message::Listen { sender: self.me, pages });
    }
    fn empties_today(&mut self, tine: &mut Tine) {
        let page = page_named(tine, self.me, "Mar 2nd, 2026");
        let snapshot = tine.authority.snapshot();
        let blocks = snapshot.pages.get(page).unwrap().blocks().map(|b| b.id);
        let seen = blocks.map(|block| authority::Seen { block, print: print(&snapshot, page, block) }).collect();
        self.wishes(tine, What::Delete(Delete { page, blocks: seen, unseen: false }));
    }
}

fn page_named(tine: &mut Tine, sender: Sender, name: &str) -> PageId {
    tine.takes(Message::PageOf { sender, name: name.into() });
    let named = |t: &Tine| {
        t.heard.iter().rev().find_map(|(_, n)| match n {
            News::Named { name: n, page } if n == name => Some(*page),
            _ => None,
        })
    };
    tine.until(|t| named(t).is_some());
    named(tine).unwrap()
}

fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    tine.until(|t| t.env.elapsed() >= end);
}
fn text(tine: &Tine, path: &str) -> String {
    tine.env.text(path).unwrap_or_default()
}
fn told(tine: &Tine) -> usize {
    let missing = |n: &News| matches!(n, News::Accepted(a) if matches!(&*a.told, [Told::NoTemplate { name, .. }] if name == "daily"));
    tine.heard.iter().filter(|(_, n)| missing(n)).count()
}

#[test]
fn a_day_begins_with_its_template_once() {
    let first = |tine: &mut Tine| {
        passes(tine, SECOND);
        assert_eq!((text(tine, TODAY), tine.begun.len()), (String::new(), 0), "nobody sees the day");
        let mut window = Window::of(tine);
        passes(tine, 3 * SECOND);
        assert_eq!(text(tine, TODAY), BEGUN);
        assert_eq!(tine.begun, [vec![Day::new(2026, 3, 2).unwrap()]]);
        window.empties_today(tine);
        passes(tine, 3 * SECOND);
        assert!(!text(tine, TODAY).contains("Morning"));
    };
    let again = |tine: &mut Tine| {
        Window::of(tine);
        passes(tine, 3 * SECOND);
        assert!(!text(tine, TODAY).contains("Morning"), "it was emptied on purpose");
    };
    lives(|env| has_files(env, None), vec![first, again]);
}
fn print(snapshot: &authority::Snapshot, page: PageId, block: authority::BlockId) -> page::Print {
    page::print_of(snapshot.pages.get(page).unwrap().block(block).unwrap(), page::Kind::Markdown)
}

/// S112.
#[test]
fn it_comes_below_what_was_typed_early_and_goes_by_one_undo() {
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            let mut window = Window::of(tine);
            window.types(tine, "Mar 2nd, 2026", "early thought");
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), format!("- early thought\n{BEGUN}"));
            window.shows(tine, "Mar 2nd, 2026");
            window.wishes(tine, What::OfCore(OfCore::Undo(UndoWhich::default())));
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), "- early thought\n");
        }],
    );
}

/// Onto an empty day it is nobody's doing: one Undo takes back what he wrote last, and never what he can't see.
#[test]
fn it_is_no_step_on_an_empty_day_nor_where_one_does_not_see_it() {
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            let mut window = Window::of(tine);
            window.types(tine, "Mar 1st, 2026", "of yesterday");
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), BEGUN);
            window.shows(tine, "Mar 2nd, 2026");
            for _ in 0..3 {
                window.wishes(tine, What::OfCore(OfCore::Undo(UndoWhich::default())));
            }
            passes(tine, 3 * SECOND);
            assert_eq!((text(tine, YESTERDAY).as_str(), text(tine, TODAY).as_str()), ("", BEGUN));
        }],
    );
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            let mut window = Window::of(tine);
            window.types(tine, "Mar 2nd, 2026", "early thought");
            passes(tine, 3 * SECOND);
            let mut other = Window::of(tine);
            other.types(tine, "Mar 1st, 2026", "of yesterday");
            other.shows(tine, "Mar 1st, 2026");
            for _ in 0..2 {
                other.wishes(tine, What::OfCore(OfCore::Undo(UndoWhich::default())));
            }
            passes(tine, 3 * SECOND);
            let today = text(tine, TODAY);
            assert!(
                text(tine, YESTERDAY).is_empty() && today.contains("weigh in") && !today.contains("early"),
                "{today}"
            );
        }],
    );
}

/// S121.
#[test]
fn nothing_comes_onto_a_day_that_was_begun_elsewhere() {
    lives(
        |env| has_files(env, Some("- from train\n")),
        vec![|tine| {
            let mut window = Window::of(tine);
            window.types(tine, "Mar 2nd, 2026", "morning");
            passes(tine, 3 * SECOND);
            let text = text(tine, TODAY);
            assert!(text.contains("- from train") && text.contains("- morning") && !text.contains("Morning"), "{text}");
        }],
    );
}

#[test]
fn what_a_command_puts_there_comes_behind_it() {
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            let page = page_of_today(tine);
            tine.asks(What::Add(Add { page, place: None, text: "- captured".into(), author: None, sent: None }));
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), format!("{BEGUN}- captured\n"));
        }],
    );
}

/// "However the day comes into being" (06).
#[test]
fn a_command_that_creates_the_page_begins_the_day() {
    fn creates(tine: &mut Tine) {
        let page = page_of_today(tine);
        tine.asks(What::CreatePage(CreatePage { page, was_free: true }));
        passes(tine, 3 * SECOND);
        let refused = tine.heard.iter().filter(|(_, n)| matches!(n, News::Refused(_))).count();
        assert_eq!(refused, 0);
    }
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            creates(tine);
            assert_eq!(text(tine, TODAY), BEGUN);
        }],
    );
    lives(
        |env| {
            has_files(env, None);
            env.put(CONFIG, "{}\n");
        },
        vec![|tine| {
            creates(tine);
            assert_eq!(tine.env.text(TODAY).as_deref(), Some(""), "without a template it is empty");
        }],
    );
}

/// What is captured stands nowhere else, so it doesn't wait for ever (Q31).
#[test]
fn a_file_that_does_not_answer_holds_it_up_for_a_while_only() {
    lives(
        |env| {
            has_files(env, None);
            env.put("/graph/pages/Far.md", "- away\n");
        },
        vec![|tine| {
            tine.hangs = Some(("Far", 60 * SECOND));
            let page = page_of_today(tine);
            tine.asks(What::Add(Add { page, place: None, text: "- captured".into(), author: None, sent: None }));
            passes(tine, 4 * SECOND);
            assert_eq!(text(tine, TODAY), "", "the template may still come");
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), "- captured\n");
            Window::of(tine);
            passes(tine, 60 * SECOND);
            assert_eq!(text(tine, TODAY), format!("- captured\n{BEGUN}"), "one Undo takes it away");
        }],
    );
}
fn page_of_today(tine: &mut Tine) -> PageId {
    let sender = tine.authority.connect_command().sender;
    page_named(tine, sender, "Mar 2nd, 2026")
}

/// S192.
#[test]
fn a_template_that_is_not_there_is_told_once() {
    lives(
        |env| {
            has_files(env, None);
            env.put(TEMPLATES, "- nothing\n");
        },
        vec![|tine| {
            let mut window = Window::of(tine);
            window.types(tine, "Mar 2nd, 2026", "typed");
            let page = page_of_today(tine);
            tine.asks(What::Add(Add { page, place: None, text: "- captured".into(), author: None, sent: None }));
            passes(tine, 3 * SECOND);
            assert_eq!((text(tine, TODAY).as_str(), told(tine)), ("- typed\n- captured\n", 1));
            tine.env.edit(TEMPLATES, |_| TEMPLATE.into());
            passes(tine, 20 * SECOND);
            assert_eq!((text(tine, TODAY).as_str(), told(tine)), ("- typed\n- captured\n", 1));
        }],
    );
}

#[test]
fn a_new_day_begins_at_midnight() {
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            tine.clock = |since| {
                let second = 55 + since.as_secs();
                let (day, second) = if second < 60 { (2, second) } else { (3, second - 60) };
                let day = Day::new(2026, 3, day).unwrap();
                let (hour, minute) = if day.day == 2 { (23, 59) } else { (0, 0) };
                Moment { day, hour, minute, second: second as u8 }
            };
            Window::of(tine);
            passes(tine, 3 * SECOND);
            assert_eq!((text(tine, TODAY).as_str(), text(tine, TOMORROW).as_str()), (BEGUN, ""));
            passes(tine, 6 * SECOND);
            assert_eq!(text(tine, TODAY), BEGUN);
            assert_eq!(text(tine, TOMORROW), BEGUN.replace("2nd", "3rd"));
        }],
    );
}

/// S191: he flies west, and it is yesterday again, which had its template and was emptied since.
#[test]
fn a_day_that_comes_again_is_not_begun_twice() {
    lives(
        |env| has_files(env, None),
        vec![|tine| {
            tine.clock = |since| {
                let (day, hour) = if (15..20).contains(&since.as_secs()) { (3, 1) } else { (2, 18) };
                Moment { day: Day::new(2026, 3, day).unwrap(), hour, minute: 0, second: 0 }
            };
            let mut window = Window::of(tine);
            passes(tine, 3 * SECOND);
            assert_eq!((text(tine, TODAY).as_str(), text(tine, TOMORROW).as_str()), (BEGUN, ""));
            window.empties_today(tine);
            passes(tine, 13 * SECOND);
            tine.takes(Message::InFront { sender: window.me, front: true }); // he looks at it, as nobody wakes for a clock that was set
            passes(tine, 3 * SECOND);
            let next = BEGUN.replace("2nd", "3rd");
            assert_eq!(text(tine, TOMORROW), next);
            passes(tine, 3 * SECOND);
            let page = page_of_today(tine);
            tine.asks(What::Add(Add { page, place: None, text: "- landed".into(), author: None, sent: None }));
            passes(tine, 3 * SECOND);
            let today = text(tine, TODAY);
            assert!(today.contains("- landed") && !today.contains("Morning"), "it was begun before: {today}");
            assert_eq!(text(tine, TOMORROW), next);
        }],
    );
}

#[test]
fn a_graph_without_journals_begins_no_day() {
    lives(
        |env| {
            has_files(env, None);
            env.put(CONFIG, "{:feature/enable-journals? false :default-templates {:journals \"Daily\"}}\n");
        },
        vec![|tine| {
            Window::of(tine);
            passes(tine, 3 * SECOND);
            assert_eq!(text(tine, TODAY), "");
        }],
    );
}

/// Whenever Tine breaks off or the power fails, the day has it once in the end.
#[test]
fn never_twice() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        has_files(&env, None);
        let begun = Begun::default();
        sim.limits = Limits { kills: 1, power_losses: 1, faults: 0, clock_jumps: 0, laggards: false, ..sim.limits };
        sim.program("tine", move |env| {
            let Some(mut tine) = opens(env, &begun) else { return };
            Window::of(&mut tine);
            let end = env.elapsed() + 2 * SECOND;
            while env.elapsed() < end {
                passes(&mut tine, SECOND / 10);
                remembers(&tine, &begun);
            }
            closes(tine, &begun);
        });
        sim.run()?;
        let text = env.text(TODAY).unwrap_or_default();
        if text == BEGUN { Ok(()) } else { Err(format!("{text:?}")) }
    };
    let searched = every(&run, 2, 1500);
    println!("{} runs, all: {}", searched.runs, searched.complete);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}
