//! What tests can ask of a test build by the environment (tests/app/NEEDS.md); a release knows nothing of it.
use crate::plugins::{Allowed, Begun, Door, Failed, Heard, Reach, Said, SwitchedOn, Tells, Why};
use authority::News;
use facts::Question;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// How long everything that is said to a window waits before it is handed on.
pub(crate) struct Slowly(Duration);

/// `TINE_TEST_ANSWER_MS=300,50`: a number for each window in the order of opening, the last for all later ones.
pub(crate) fn answers_wait(window: usize) -> Slowly {
    let list =
        if cfg!(debug_assertions) { std::env::var("TINE_TEST_ANSWER_MS").unwrap_or_default() } else { String::new() };
    let numbers: Vec<u64> = list.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    let mine = numbers.get(window.saturating_sub(1)).or(numbers.last());
    Slowly(Duration::from_millis(mine.copied().unwrap_or(0)))
}

/// `TINE_TEST_FAULT_ASKED=word`: a question with this word in it is one too many.
pub(crate) fn breaks_down_over(question: &Question, number: u64) {
    static HELD: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("TINE_TEST_HELD_ASKED").ok());
    if cfg!(debug_assertions)
        && let Some((word, gate)) = HELD.as_deref().and_then(|s| s.split_once(':'))
        && format!("{question:?}").contains(word)
    {
        eprintln!("trial: asked {number}");
        while !std::path::Path::new(gate).exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    static FAULT: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("TINE_TEST_FAULT_ASKED").ok());
    if let (true, Some(word)) = (cfg!(debug_assertions), &*FAULT) {
        assert!(!format!("{question:?}").contains(word.as_str()), "TINE_TEST_FAULT_ASKED");
    }
}

/// `TINE_TEST_HELD=word:path`: what is said with this word in it is held back until there is a file at the path. All else goes on.
fn held(news: Receiver<News>) -> Receiver<News> {
    let held = if cfg!(debug_assertions) { std::env::var("TINE_TEST_HELD").unwrap_or_default() } else { String::new() };
    let Some((word, path)) = held.split_once(':').map(|(word, path)| (word.to_owned(), PathBuf::from(path))) else {
        return news;
    };
    let (on, out) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut back = vec![];
        loop {
            let come = news.recv_timeout(Duration::from_millis(20));
            if path.exists() && back.drain(..).any(|n| on.send(n).is_err()) {
                return;
            }
            let is_over = match come {
                Ok(n) if !path.exists() && format!("{n:?}").contains(&word) => {
                    back.push(n);
                    false
                }
                Ok(n) => on.send(n).is_err(),
                Err(e) => e == RecvTimeoutError::Disconnected,
            };
            if is_over {
                return;
            }
        }
    });
    out
}

/// `TINE_TEST_LAST_GRAPH_HELD=path`: which graph was used last is not written until there is a file at the path.
pub(crate) fn last_graph_waits() {
    let held = if cfg!(debug_assertions) { std::env::var_os("TINE_TEST_LAST_GRAPH_HELD") } else { None };
    while held.as_ref().is_some_and(|path| !PathBuf::from(path).exists()) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `TINE_TEST_PLUGINS_REST_MS=2000`: a plugin rests when it has had nothing to do for so long.
pub(crate) fn plugins_rest() -> Option<Duration> {
    static REST: LazyLock<Option<u64>> =
        LazyLock::new(|| std::env::var("TINE_TEST_PLUGINS_REST_MS").ok().and_then(|ms| ms.parse().ok()));
    if cfg!(debug_assertions) { REST.map(Duration::from_millis) } else { None }
}

/// `TINE_TEST_PLUGINS_TIME_MS=3000`: a plugin may be so long at what it was given.
pub(crate) fn plugins_time() -> Option<Duration> {
    static TIME: LazyLock<Option<u64>> =
        LazyLock::new(|| std::env::var("TINE_TEST_PLUGINS_TIME_MS").ok().and_then(|ms| ms.parse().ok()));
    if cfg!(debug_assertions) { TIME.map(Duration::from_millis) } else { None }
}

/// What a test sends at the door of plugins, with the name of a plugin. With the first `Begin` the test itself is the door.
#[derive(Deserialize)]
enum Played {
    Begin {
        of: String,
        program: String,
    },
    Say {
        of: String,
        line: String,
    },
    Needs {
        of: String,
        is_needed: bool,
    },
    End {
        of: String,
    },
    OnAgain {
        of: String,
    },
    SwitchOn {
        of: String,
        program: String,
        reads: Reach,
        changes: Reach,
    },
    SwitchOff {
        of: String,
    },
    /// This command of its is chosen in the window in front, as soon as the window has it.
    Press {
        of: String,
        command: String,
    },
}

/// What it gets: what a plugin has said, or how a wish for it went.
#[derive(Serialize)]
struct Back {
    of: String,
    kind: &'static str,
    text: String,
}

/// `TINE_TEST_PLUGINS=port`: for each graph that is opened the app goes to this port, where a test is at the door of plugins.
/// Each `Played` and each `Back` is a line of JSON.
pub(crate) fn is_at_the_door(door: &Arc<Door>, presses: impl Fn(&str, &str) -> bool + Send + 'static) {
    let port = if cfg!(debug_assertions) { std::env::var("TINE_TEST_PLUGINS").ok() } else { None };
    let Some(port) = port.and_then(|port| port.parse::<u16>().ok()) else { return };
    let door = Arc::downgrade(door);
    std::thread::spawn(move || {
        let test = TcpStream::connect(("127.0.0.1", port)).expect("the test listens");
        let hears = |mut back: TcpStream| {
            move |of: String, kind: &'static str, text: String| {
                let heard = serde_json::to_string(&Back { of, kind, text }).expect("letters");
                let _ = back.write_all((heard + "\n").as_bytes());
            }
        };
        let mut went = hears(test.try_clone().expect("a hand"));
        let mut plays = Some(hears(test.try_clone().expect("a second hand")));
        for line in BufReader::new(test).lines().map_while(Result::ok) {
            let Some(door) = door.upgrade() else { return };
            let plugins = &door.plugins;
            match serde_json::from_str(&line).expect("a line of the test's") {
                Played::Begin { of, program } => {
                    if let Some(mut hears) = plays.take() {
                        let (heard, tells) = (plugins.heard().expect("the door has no plugin"), door.tells.clone());
                        std::thread::spawn(move || {
                            for Heard { of, said, taken: _taken, .. } in heard {
                                match said {
                                    Said::Line(line) => hears(of, "line", line),
                                    Said::DoneWith => hears(of, "done", String::new()),
                                    Said::Fault(why) => hears(of, "fault", why),
                                    Said::Ended(why) => {
                                        if why == Why::Ate {
                                            tells(Tells::Failed { of: of.clone(), why: Failed::Ate, to: None });
                                        }
                                        hears(of, "ended", format!("{why:?}"));
                                    }
                                }
                            }
                        });
                    }
                    let mut begun = plugins.begin(&of, &program);
                    while begun == Begun::NotHere {
                        std::thread::sleep(Duration::from_millis(10)); // the graph is opened before the app stands
                        begun = plugins.begin(&of, &program);
                    }
                    went(of, "begun", format!("{begun:?}"));
                }
                Played::Say { of, line } => {
                    let runs = plugins.say(&of, &line);
                    went(of, "said", runs.to_string());
                }
                Played::Needs { of, is_needed } => plugins.needs(&of, is_needed),
                Played::End { of } => plugins.end(&of),
                Played::OnAgain { of } => plugins.is_on_again(&of),
                Played::SwitchOn { of, program, reads, changes } => {
                    door.switch_on(SwitchedOn { name: of, program, allowed: Allowed { reads, changes } });
                }
                Played::SwitchOff { of } => door.switch_off(&of),
                Played::Press { of, command } => {
                    while !presses(&of, &command) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    went(of, "pressed", command);
                }
            }
        }
    });
}

impl Slowly {
    /// The same in the same order, each so much later than it came.
    pub(crate) fn of(self, news: Receiver<News>) -> Box<dyn Iterator<Item = News> + Send> {
        let news = held(news);
        if self.0.is_zero() {
            return Box::new(news.into_iter());
        }
        let (stamped, late) = std::sync::mpsc::channel();
        std::thread::spawn(move || news.into_iter().try_for_each(|n| stamped.send((Instant::now(), n)).map_err(drop)));
        Box::new(late.into_iter().map(move |(came, news)| {
            std::thread::sleep((came + self.0).saturating_duration_since(Instant::now()));
            news
        }))
    }
}
