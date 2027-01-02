//! A window asks and is answered, now and after each change; over the real store and a real folder.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)] // the test puts files where the store finds them
use authority::Running;
use doors::{Begin, FromWindow, Show, ToWindow, Windows};
use facts::{Answer, Found, Hit, Question, Whole};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(10);

struct Place(PathBuf);

impl Place {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let place = Place(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{now}")));
        for folder in ["graph/pages", "graph/journals", "graph/logseq", "drawers"] {
            fs::create_dir_all(place.0.join(folder)).unwrap();
        }
        files.iter().for_each(|(path, text)| place.put(path, text));
        place
    }
    fn put(&self, path: &str, text: &str) {
        fs::write(self.0.join("graph").join(path), text).unwrap();
    }
    fn open(&self) -> Window {
        let graph = Running::open(&self.0.join("graph"), &self.0.join("drawers"), false).unwrap();
        let windows = Windows::new(graph.clone(), &self.0.join("graph"), self.0.join("drawers"));
        let name = windows.planned(Begin::With(Show::Journal)).name;
        let (_, come) = windows.opened(&name).unwrap();
        Window { graph, windows, name, come, broken: Cell::default(), others: RefCell::default() }
    }
}

/// The graph's settings are read just after it is open, and the first window asks for them at once, also on a busy computer.
#[test]
fn the_first_window_begins_with_the_home_page() {
    let place =
        Place::new("home", &[("logseq/config.edn", "{:default-home {:page \"Ada\"}}"), ("pages/Ada.md", "- a\n")]);
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Windows Server lets each of them run for a fifth of a second before the next one: then it is no longer a slow start
        let busy = if cfg!(windows) { 1 } else { 4 * std::thread::available_parallelism().map_or(4, usize::from) };
        for _ in 0..busy {
            scope.spawn(|| {
                while !is_over.load(Relaxed) {
                    std::hint::spin_loop()
                }
            });
        }
        let others: Vec<_> = (0..40)
            .filter(|_| {
                let graph = Running::open(&place.0.join("graph"), &place.0.join("drawers"), false).unwrap();
                let begins = Windows::new(graph.clone(), &place.0.join("graph"), place.0.join("drawers")).begins();
                graph.close(LONG);
                !matches!(&begins[..], [Begin::With(Show::Page(page))] if page == "Ada")
            })
            .collect();
        is_over.store(true, Relaxed);
        assert_eq!(others, [] as [i32; 0], "these starts showed something else");
    });
}

struct Window {
    graph: Running,
    windows: Windows,
    name: String,
    come: Receiver<ToWindow>,
    /// So many answers said that Tine broke down.
    broken: Cell<usize>,
    /// Came while the answer to another number was waited for: which comes first is not promised.
    others: RefCell<Vec<(u64, Option<Answer>)>>,
}

impl Window {
    fn says(&self, message: FromWindow) {
        self.windows.hear(&self.name, vec![message]);
    }
    fn asks(&self, number: u64, question: Question, most: usize) {
        self.says(FromWindow::Ask { number, question, most, instead_of: None });
    }
    /// The next answer to this number, for which this is so: its revision, how many rows it has, and how many more there are.
    fn hears(&self, number: u64, is_so: impl Fn(usize, usize) -> bool) -> (u64, usize, usize) {
        let until = Instant::now() + LONG;
        loop {
            let kept = self.others.borrow().iter().position(|(to, _)| *to == number);
            let (to, answer) = if let Some(at) = kept {
                self.others.borrow_mut().remove(at)
            } else {
                let left = until.saturating_duration_since(Instant::now());
                let message = self.come.recv_timeout(left).unwrap_or_else(|_| panic!("no such answer to {number}"));
                let ToWindow::Answer { number: to, answer } = message else { continue };
                (to, answer)
            };
            if to != number && answer.is_some() {
                self.others.borrow_mut().push((to, answer));
                continue;
            }
            let Some(answer) = answer else {
                self.broken.set(self.broken.get() + 1);
                continue;
            };
            let rows = match &answer.rows {
                Found::Names(names) => names.len(),
                Found::Used(used) => used.len(),
                Found::Endings(endings) => endings.len(),
                Found::Outline(outline) => outline.rows.len(),
                Found::Blocks(pages) => pages.iter().map(|page| page.blocks.len()).sum(),
                Found::Kinds(kinds) => kinds.len(),
                Found::NotRun(_)
                | Found::Around(_)
                | Found::Text(_)
                | Found::InColumn(_)
                | Found::Taken(_)
                | Found::Printed(_)
                | Found::Quotes(_)
                | Found::Conditions(_)
                | Found::Proposed(_) => 0,
            };
            if answer.whole == Whole::Yes && is_so(rows, answer.more) {
                return (answer.revision, rows, answer.more);
            }
        }
    }
    /// What was answered until this was said.
    fn stands(&self, number: u64) -> Vec<Answer> {
        let mut heard = vec![];
        loop {
            match self.come.recv_timeout(LONG).expect("the answers stand") {
                ToWindow::AnswersStand(to) if to == number => return heard,
                ToWindow::Answer { answer, .. } => heard.extend(answer),
                _ => {}
            }
        }
    }
    fn hears_nothing(&self, number: u64, for_so_long: Duration) {
        let until = Instant::now() + for_so_long;
        loop {
            match self.come.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(ToWindow::Answer { number: to, .. }) => assert_ne!(to, number),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return,
                Err(e) => panic!("{e}"),
            }
        }
    }
}

fn words(typed: &str) -> Question {
    Question::Words { typed: typed.into(), on: None }
}

#[test]
fn an_answer_follows_the_graph() {
    let place = Place::new("follows", &[("pages/a.md", "- soil\n- [[b]]\n"), ("pages/b.md", "- dry soil\n")]);
    let window = place.open();
    window.asks(1, words("soil"), 50);
    window.asks(2, Question::LinksTo { page: "b".into(), words: String::new(), filters: None }, 50);
    window.asks(3, Question::Names { typed: "c".into() }, 50);
    let (before, ..) = window.hears(1, |rows, _| rows == 2);
    window.hears(2, |rows, _| rows == 1);
    window.hears(3, |rows, _| rows == 0);
    // another program writes
    place.put("pages/b.md", "- dry\n");
    let (after, ..) = window.hears(1, |rows, _| rows == 1);
    assert!(after > before);
    place.put("pages/c.md", "- [[B]] and soil\n");
    window.hears(1, |rows, _| rows == 2);
    window.hears(2, |rows, _| rows == 2);
    window.hears(3, |rows, _| rows == 1);
}

#[test]
fn a_page_that_another_program_deletes() {
    let place = Place::new("deleted", &[("pages/a.md", "- [[b]]\n"), ("pages/b.md", "- dry soil\n")]);
    let window = place.open();
    window.asks(1, words("soil"), 50);
    window.hears(1, |rows, _| rows == 1);
    fs::remove_file(place.0.join("graph/pages/b.md")).unwrap();
    window.hears(1, |rows, _| rows == 0);
    place.put("pages/b.md", "- dry soil\n");
    window.hears(1, |rows, _| rows == 1);
}

#[test]
fn more_and_no_more() {
    let text: String = (0..80).map(|n| format!("- leaf {n}\n")).collect();
    let place = Place::new("more", &[("pages/a.md", &text)]);
    let window = place.open();
    window.asks(1, words("leaf"), 50);
    assert_eq!(window.hears(1, |rows, _| rows > 0).2, 30);
    window.asks(1, words("leaf"), 100);
    window.hears(1, |rows, more| (rows, more) == (80, 0));
    // the same number asks something else: it has no answer to the first question any more
    window.asks(1, words("\"leaf 7\""), 50);
    window.hears(1, |rows, _| rows == 11);
    window.asks(2, words("other"), 50);
    window.hears(2, |rows, _| rows == 0);
    window.says(FromWindow::AskedNoMore(1));
    place.put("pages/b.md", "- leaf 7 and other\n");
    window.hears(2, |rows, _| rows == 1);
    window.hears_nothing(1, Duration::from_millis(500));
}

/// A question that takes the place of another has an answer of its own, and the old one is followed no more.
#[test]
fn one_question_instead_of_another() {
    let place = Place::new("instead", &[("pages/a.md", "- leaf\n- leaf and root\n")]);
    let window = place.open();
    window.asks(1, words("leaf"), 50);
    window.hears(1, |rows, _| rows == 2);
    let ask = |number, old, sought| {
        window.says(FromWindow::Ask { number, question: words(sought), most: 50, instead_of: Some(old) });
    };
    ask(2, 1, "root");
    window.hears(2, |rows, _| rows == 1);
    ask(3, 2, "leaf");
    ask(4, 3, "root"); // perhaps before the third was answered
    window.hears(4, |rows, _| rows == 1);
    place.put("pages/b.md", "- leaf and root\n");
    window.hears(4, |rows, _| rows == 2);
    window.hears_nothing(1, Duration::from_millis(300));
    window.hears_nothing(2, Duration::from_millis(1));
}

/// Whoever changes something else changes no answer, and the window hears of none.
#[test]
fn an_answer_that_stands_is_not_sent_again() {
    let place = Place::new("stands", &[("pages/a.md", "- soil\n"), ("pages/b.md", "- other\n")]);
    let window = place.open();
    window.asks(1, words("soil"), 50);
    window.asks(2, words("other"), 50);
    window.hears(1, |rows, _| rows == 1);
    window.hears(2, |rows, _| rows == 1);
    place.put("pages/b.md", "- other\n- other\n");
    window.hears(2, |rows, _| rows == 2);
    window.hears_nothing(1, Duration::from_millis(300));
    assert!(window.others.borrow().iter().all(|(number, _)| *number != 1), "nor while the other was waited for");
    window.asks(1, words("soil"), 50);
    window.hears(1, |rows, _| rows == 1);
}

/// Who asks whether the answers stand is told so behind those that know of all that the graph said by then.
#[test]
fn answers_stand_when_they_know_of_all_that_was_done() {
    let place = Place::new("stand", &[("pages/a.md", "- soil\n")]);
    let window = place.open();
    window.says(FromWindow::DoAnswersStand(7));
    assert_eq!(window.stands(7).len(), 0, "nothing was asked");
    window.asks(1, words("soil"), 50);
    let (before, ..) = window.hears(1, |rows, _| rows == 1);
    place.put("pages/b.md", "- soil\n");
    let until = Instant::now() + LONG;
    while window.graph.snapshot().revision == before {
        assert!(Instant::now() < until, "the file is not taken in");
        std::thread::yield_now();
    }
    let now = window.graph.snapshot().revision;
    window.says(FromWindow::DoAnswersStand(8));
    let heard = window.stands(8);
    assert!(heard.last().is_some_and(|answer| answer.revision >= now), "{heard:?}");
}

/// All at first, then those that change or lose their file, until the window wants to hear no more of it.
#[test]
fn when_the_pages_were_changed_last() {
    let place = Place::new("changes", &[("pages/a.md", "- soil\n"), ("pages/b.md", "- other\n")]);
    let long_ago = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    for page in ["a", "b"] {
        let file = fs::File::options().write(true).open(place.0.join(format!("graph/pages/{page}.md"))).unwrap();
        file.set_modified(long_ago).unwrap();
    }
    let window = place.open();
    let next = |window: &Window| {
        let until = Instant::now() + LONG;
        loop {
            let message = window.come.recv_timeout(until.saturating_duration_since(Instant::now())).unwrap();
            if let ToWindow::LastChanges(times) = message {
                break times;
            }
        }
    };
    while window.graph.snapshot().reading {
        std::thread::sleep(Duration::from_millis(5));
    }
    window.says(FromWindow::LastChanges(true));
    let first = next(&window);
    assert_eq!(first.iter().map(|(_, time)| *time).collect::<Vec<_>>(), [Some(1_700_000_000_000.0); 2]);
    place.put("pages/b.md", "- other\n- more\n");
    let b = window.graph.snapshot().pages.iter().find(|p| p.name == "b").unwrap().id;
    // that the reading is over may be told only now, and then all come once more
    let is_new = |(page, time): &(_, Option<f64>)| *page == b && *time > Some(1_700_000_000_000.0);
    while !next(&window).iter().any(is_new) {}
    place.put("pages/b.md", "- other\n- more\n- still more\n");
    let then = next(&window);
    assert!(matches!(&then[..], [one] if is_new(one)), "{then:?}");
    // a page that has lost its file has no time any more
    fs::remove_file(place.0.join("graph/pages/b.md")).unwrap();
    assert_eq!(next(&window), [(b, None)]);
    window.says(FromWindow::LastChanges(false));
}

/// A window hears once that every file was read, also one that comes later.
#[test]
fn when_all_is_read() {
    let place = Place::new("all-read", &[("pages/a.md", "- soil\n"), ("pages/b.md", "- other\n")]);
    let window = place.open();
    let hears = |come: &std::sync::mpsc::Receiver<ToWindow>| {
        let until = Instant::now() + LONG;
        while !matches!(come.recv_timeout(until.saturating_duration_since(Instant::now())).unwrap(), ToWindow::AllRead)
        {
        }
    };
    hears(&window.come);
    assert!(!window.graph.snapshot().reading);
    let (_, again) = window.windows.opened(&window.name).unwrap();
    hears(&again);
}

#[test]
fn a_window_that_is_closed_asks_no_more() {
    let place = Place::new("closed", &[("pages/a.md", "- soil\n")]);
    let window = place.open();
    window.asks(1, words("soil"), 50);
    window.hears(1, |rows, _| rows == 1);
    window.windows.closed(&window.name);
    place.put("pages/a.md", "- soil\n- soil\n");
    let until = Instant::now() + LONG;
    while window.graph.snapshot().pages.iter().all(|page| page.row().len() < 3) {
        // Without a window in front nothing is looked at unasked (D12).
        assert!(Instant::now() < until, "no notice of the change: are all of this user's inotify instances taken?");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    while let Ok(message) = window.come.try_recv() {
        assert!(!matches!(message, ToWindow::Answer { answer: Some(a), .. } if is_two(&a.rows)));
    }
}

/// A fault of ours in one question costs no other its answer, and it may be asked again.
#[test]
fn a_question_that_breaks_tine_costs_no_other() {
    let fault = "TINE_TEST_FAULT_ASKED";
    if std::env::var(fault).is_err() {
        let mut alone = std::process::Command::new(std::env::current_exe().unwrap());
        let alone = alone.args(["--exact", "a_question_that_breaks_tine_costs_no_other"]).env(fault, "poison");
        return assert!(alone.status().unwrap().success());
    }
    let place = Place::new("breaks", &[("pages/a.md", "- soil and poison\n")]);
    let window = place.open();
    for _ in 0..2 {
        window.asks(1, words("poison"), 50);
        window.asks(2, words("soil"), 50);
        window.hears(2, |rows, _| rows == 1);
    }
    place.put("pages/a.md", "- soil and poison\n- soil\n");
    window.hears(2, |rows, _| rows == 2);
    assert!(window.broken.get() >= 3, "{}", window.broken.get());
}

fn is_two(rows: &Found) -> bool {
    let two = |hits: &[Hit]| hits.len() == 2;
    matches!(rows, Found::Blocks(pages) if pages.iter().any(|page| two(&page.blocks)))
}
