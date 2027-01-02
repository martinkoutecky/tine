//! The history (D11), in the simulated world: whatever Tine wrote into a file, wrote over or took in stands somewhere, also when the
//! logs are given up at once. `TIMES=20` makes twenty times as many runs.

#[allow(unreachable_pub, dead_code)]
mod caller;

use caller::{Deed::*, *};
use sim_world::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, UNIX_EPOCH};
use store::*;

type Checked = Result<(), String>;

const A: &str = "pages/a.md";
const A_PATH: &str = "/graph/pages/a.md";
const OLD: &str = "- one\n";
/// The logs are given up as soon as a newer one stands.
const AT_ONCE: Sizes = Sizes { young: Duration::ZERO, ..SMALL };
const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 200_000 };
const KILLS: Limits = Limits { kills: 2, ..NOTHING };
const POWER: Limits = Limits { power_losses: 1, kills: 1, ..NOTHING };
const FAULTS: Limits = Limits { faults: 2, kills: 1, ..NOTHING };

fn times() -> usize {
    std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1)
}

fn once(run: impl Fn(&mut Sim) -> Checked) {
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

fn try_all(run: impl Fn(&mut Sim) -> Checked, limits: Limits) {
    let run = |in_turn: bool| {
        let run = &run;
        move |sim: &mut Sim| {
            sim.limits = Limits { in_turn, ..limits };
            run(sim)
        }
    };
    let searched = every(&run(true), 2, 2000 * times());
    println!("{} runs{}", searched.runs, if searched.complete { ", all there are" } else { "" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
    if let Some(failure) = by_chance(&run(false), 0..(400 * times()) as u64) {
        panic!("by chance: {failure}");
    }
}

fn in_drawers(env: &Env, folder: &str) -> Vec<String> {
    env.files(DRAWERS).into_iter().filter(|path| path.contains(folder)).collect()
}

/// What stands in the files below these folders of a drawer.
fn said(env: &Env, folders: &[&str]) -> String {
    let files: Vec<String> = folders.iter().flat_map(|folder| in_drawers(env, folder)).collect();
    String::from_utf8_lossy(&texts_in(&files, |path| env.bytes(path))).into_owned()
}

/// The whole texts that stood in files.
type Stood = Rc<RefCell<Vec<String>>>;

fn all_stand(env: &Env, stood: &Stood) -> Checked {
    let kept = in_drawers(env, "/kept/").into_iter().filter_map(|path| env.text(&path));
    let all = said(env, &["/history/", "/log/"]) + &kept.collect::<String>();
    let all = all + "\non the page:\n" + &env.text(A_PATH).unwrap_or_default();
    match stood.borrow().iter().find(|text| !all.contains(*text)) {
        Some(text) => Err(format!("{text:?} is gone. There are:\n{all}")),
        None => Ok(()),
    }
}

fn graph(env: &Env, home: fn() -> Settings) -> Checked {
    env.set("/", |s| *s = home());
    env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
    env.put(A_PATH, OLD);
    Ok(())
}

// ---- By hand, without a caller in between

struct Tine {
    env: Env,
    store: Store,
    news: Rc<Receiver<Message>>,
}

fn wait_in<T: 'static>(env: &Env, news: &Rc<Receiver<Message>>, wanted: impl Fn(Message) -> Option<T> + 'static) -> T {
    let (news, found) = (news.clone(), Rc::new(RefCell::new(None)));
    let there = found.clone();
    env.wait_for(move || {
        let mut there = there.borrow_mut();
        while there.is_none() {
            let Ok(message) = news.try_recv() else { break };
            assert!(message != Message::Broken, "a thread of the store has panicked");
            *there = wanted(message);
        }
        there.is_some()
    });
    found.take().expect("it was waited for")
}

impl Tine {
    fn open(env: &Env, sizes: Sizes) -> Option<Tine> {
        Tine::open_at(env, GRAPH, sizes)
    }

    /// `None`: a call failed.
    fn open_at(env: &Env, graph: &str, sizes: Sizes) -> Option<Tine> {
        let (sender, news) = channel::<Message>();
        let (store, _) = open_in(env.clone(), Path::new(graph), Path::new(DRAWERS), false, sender, sizes).ok()?;
        Some(Tine { env: env.clone(), store, news: Rc::new(news) })
    }

    fn wait<T: 'static>(&self, wanted: impl Fn(Message) -> Option<T> + 'static) -> T {
        wait_in(&self.env, &self.news, wanted)
    }

    /// Until it stands in the file; `false`: it was refused.
    fn save(&self, page: &str, from: Option<&str>, to: &str) -> bool {
        self.save_after(page, from, to, vec![])
    }

    fn save_after(&self, page: &str, from: Option<&str>, to: &str, taken_in: Vec<SightingId>) -> bool {
        let errand = Errand { path: path(page), from: from.and_then(held), to: held(to) };
        let entry = Entry { errands: vec![errand], taken_in, ..Entry::default() };
        let Logging { ticket, errands } = self.store.log(entry);
        let number = errands[0];
        self.wait(move |m| match m {
            Message::Finished(_, n, _) if n == number => Some(true),
            Message::Failed(t, _) if t == ticket => Some(false),
            _ => None,
        })
    }

    fn logs(&self, entry: Entry) -> bool {
        let Logging { ticket, .. } = self.store.log(entry);
        self.wait(move |m| match m {
            Message::Flushed(t) if t == ticket => Some(true),
            Message::Failed(t, _) if t == ticket => Some(false),
            _ => None,
        })
    }

    fn history(&self, page: Option<&str>) -> History {
        let ticket = self.store.history(page.map(path).as_ref());
        self.wait(move |m| if let Message::History(t, all) = m { (t == ticket).then_some(all) } else { None }).unwrap()
    }

    /// No log waits any more.
    fn rest(&self) -> History {
        loop {
            self.env.sleep(Duration::from_secs(25));
            let history = self.history(None);
            if history.waiting == 0 {
                return history;
            }
        }
    }

    fn versions(&self, page: &str) -> Vec<OldVersion> {
        let ticket = self.store.versions(&path(page), reading());
        self.wait(move |m| match m {
            Message::Versions(t, all) if t == ticket => Some(all.unwrap()),
            _ => None,
        })
    }

    fn version(&self, page: &str, id: &VersionId) -> Option<String> {
        let ticket = self.store.read_version(&path(page), id);
        self.wait(move |m| match m {
            Message::VersionRead(t, text) if t == ticket => Some(text.ok()),
            _ => None,
        })
        .map(|text| String::from_utf8(text.to_vec()).unwrap())
    }

    fn empty(&self, page: Option<&str>) -> bool {
        let ticket = self.store.empty(page.map(path).as_ref(), page.unwrap_or_default());
        self.wait(move |m| match m {
            Message::Emptied(t) if t == ticket => Some(true),
            Message::Failed(t, _) if t == ticket => Some(false),
            _ => None,
        })
    }

    fn close(self) {
        let Tine { env, store, news } = self;
        store.close();
        wait_in(&env, &news, |m| (m == Message::Closed).then_some(()));
    }
}

/// In one run of the program, without disasters.
fn by_hand(run: impl Fn(&Env) + 'static) {
    let run = Rc::new(run);
    once(move |sim| {
        graph(&sim.env(), Settings::ext4)?;
        sim.limits = Limits { steps: 3_000_000, ..NOTHING };
        let run = run.clone();
        sim.program("tine", move |env| run(env));
        sim.run()
    });
}

// ---- Nothing is lost on the way there

/// He types, and it is saved. The log that knows it is given up; then an old copy is written over the page, and Tine opens
/// again: too late to put back what he has typed. Where does it stand?
fn a_stale_copy(sim: &mut Sim, home: fn() -> Settings) -> Result<Stood, String> {
    graph(&sim.env(), home)?;
    let stood = Stood::default();
    let all = stood.clone();
    let believed = Shared::default();
    sim.program("tine", move |env| {
        tine(AT_ONCE, &[Type(A, "- mine"), Pause(1500), Type(A, "- more")], believed.clone())(env);
        tine(AT_ONCE, &[], believed.clone())(env);
        // What was saved while the log took nothing no log knows if Tine died before it was back: that is not promised.
        let took_nothing = believed.borrow().messages.iter().any(|m| m.starts_with("LogStuck(Some"));
        if env.life() == 0 || !took_nothing {
            all.borrow_mut().extend(env.text(A_PATH));
        }
        env.edit_for_good(A_PATH, |_| OLD.into());
        tine(AT_ONCE, &[], believed.clone())(env);
    });
    sim.run()?;
    Ok(stood)
}

#[test]
fn without_the_history_a_text_would_be_lost() {
    once(|sim| {
        let stood = a_stale_copy(sim, Settings::ext4)?;
        let env = sim.env();
        all_stand(&env, &stood)?;
        assert_eq!(env.text(A_PATH).as_deref(), Some(OLD), "too late to put it back");
        in_drawers(&env, "/history/").iter().for_each(|path| env.remove(Path::new(path)).unwrap());
        assert!(all_stand(&env, &stood).is_err(), "it stands in the history alone");
        Ok(())
    });
}

#[test]
fn killed_on_the_way() {
    try_all(|sim| a_stale_copy(sim, Settings::ext4).and_then(|stood| all_stand(&sim.env(), &stood)), KILLS);
}

#[test]
fn the_power_goes_on_the_way() {
    try_all(|sim| a_stale_copy(sim, Settings::plain).and_then(|stood| all_stand(&sim.env(), &stood)), POWER);
}

#[test]
fn calls_fail_on_the_way() {
    fn home() -> Settings {
        use Fault::*;
        Settings { faults: vec![NoSpace, Denied, Busy, Io, LostAnswer], ..Settings::ext4() }
    }
    try_all(|sim| a_stale_copy(sim, home).and_then(|stood| all_stand(&sim.env(), &stood)), FAULTS);
}

/// Tine is started and closed again and again, so quickly that nothing is sorted in meanwhile.
#[test]
fn short_lives() {
    let run = |sim: &mut Sim| {
        graph(&sim.env(), Settings::plain)?;
        let stood = Stood::default();
        let all = stood.clone();
        sim.program("tine", move |env| {
            for (from, to) in [(OLD, "- two\n"), ("- two\n", "- three\n"), ("- three\n", "- four\n")] {
                let Some(tine) = Tine::open(env, AT_ONCE) else { continue };
                if env.text(A_PATH).as_deref() == Some(from) && tine.save(A, Some(from), to) {
                    all.borrow_mut().extend([from.into(), to.into()]);
                }
                tine.close();
            }
        });
        sim.run()?;
        all_stand(&sim.env(), &stood)
    };
    once(run);
    try_all(run, KILLS);
    try_all(run, POWER);
}

#[test]
fn many_short_lives_do_not_pile_up() {
    by_hand(|env| {
        for _ in 0..40 {
            let tine = Tine::open(env, AT_ONCE).unwrap();
            env.sleep(Duration::from_secs(1));
            tine.close();
        }
        let logs = in_drawers(env, "/log/").len();
        assert!(logs < 25, "{logs} logs");
    });
}

/// The drive is full when the texts are to be copied: it is told once, he can go on saving, and later all is there.
#[test]
fn full_in_the_middle() {
    by_hand(|env| {
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        env.sleep(Duration::from_secs(5));
        env.set("/", |s| s.space = Some(100));
        tine.wait(|m| if let Message::HistoryLate(why) = m { why } else { None });
        assert!(in_drawers(env, "/history/").is_empty(), "half of a file is left");
        env.sleep(Duration::from_secs(100));
        assert!(said(env, &["/log/"]).contains("- two"));
        env.set("/", |s| s.space = None);
        // the first word since: it was not told again and again
        assert!(tine.wait(|m| if let Message::HistoryLate(why) = m { Some(why.is_none()) } else { None }));
        assert!(said(env, &["/history/"]).contains("- two"));
        assert!(tine.save(A, Some("- two\n"), "- three\n"));
        tine.close();
    });
}

// ---- While the log takes nothing (D10)

/// The drive of the logs is full for a while; he types, and what was there before is swapped out. The logs know of both
/// when they are back.
#[test]
fn saved_without_the_log() {
    let run = |sim: &mut Sim| {
        graph(&sim.env(), Settings::ext4)?;
        let stood = Stood::default();
        let all = stood.clone();
        sim.program("tine", move |env| {
            let deeds: &[Deed] = &[Type(A, "- mine"), Pause(900), Type(A, "- more"), Pause(900), Type(A, "- still")];
            if env.life() == 0 {
                let is_full = env.clone();
                env.spawn(move |env| {
                    env.sleep(Duration::from_millis(400));
                    is_full.set("/", |s| s.space = Some(0));
                    env.sleep(Duration::from_secs(20));
                    is_full.set("/", |s| s.space = None);
                });
            } else {
                env.set("/", |s| s.space = None);
            }
            tine(TINY, deeds, Shared::default())(env);
            if env.life() == 0 {
                let texts = ["- one\n- mine\n", "- one\n- mine\n- more\n", "- one\n- mine\n- more\n- still\n"];
                all.borrow_mut().extend(texts.map(String::from));
            }
            tine(AT_ONCE, &[], Shared::default())(env);
        });
        sim.run()?;
        all_stand(&sim.env(), &stood)
    };
    once(run);
    try_all(run, KILLS);
}

// ---- The bound

const PAGES: [&str; 20] = [
    "pages/01.md",
    "pages/02.md",
    "pages/03.md",
    "pages/04.md",
    "pages/05.md",
    "pages/06.md",
    "pages/07.md",
    "pages/08.md",
    "pages/09.md",
    "pages/10.md",
    "pages/11.md",
    "pages/12.md",
    "pages/13.md",
    "pages/14.md",
    "pages/15.md",
    "pages/16.md",
    "pages/17.md",
    "pages/18.md",
    "pages/19.md",
    "pages/20.md",
];

#[test]
fn a_flood_of_an_hour_leaves_the_other_pages_alone() {
    flood(60, 1 << 12, 1 << 19);
}

#[test]
#[ignore = "minutes: the simulated drive gets slower with each call; `costs` does it on a real one"]
fn a_flood_of_four_hours_leaves_the_other_pages_alone() {
    flood(240, 1 << 14, 200 << 14);
}

/// Tine and another program write a big page each minute, beside twenty small pages. The page has a sixty-fourth of a
/// megabyte; in an hour the history has room for a quarter of what comes.
fn flood(minutes: usize, log: usize, room: u64) {
    by_hand(move |env| {
        let tine = Tine::open(env, Sizes { history: room, log, readers: 1, ..Sizes::USUAL }).unwrap();
        for page in PAGES {
            assert!(tine.save(page, None, &format!("- first of {page}\n")));
            assert!(tine.save(page, Some(&format!("- first of {page}\n")), &format!("- second of {page}\n")));
        }
        // no two alike, and none a little different from the one before
        let big = |n: usize| {
            (0..512).map(|i| format!("- {:028x}\n", (i * 7919 + n) as u128 * 0x9e37_79b9_7f4a_7c15)).collect::<String>()
        };
        let (mut before, mut seen) = (None, vec![]);
        for minute in 0..minutes {
            let (ours, theirs) = (big(2 * minute), big(2 * minute + 1));
            assert!(tine.save_after("pages/big.md", before.as_deref(), &ours, seen));
            env.put("/graph/pages/big.md", &theirs);
            seen = tine.wait(|m| match m {
                Message::Changed(all) if all.iter().any(|s| s.path == path("pages/big.md")) => {
                    Some(all.into_iter().map(|s| s.id).collect())
                }
                _ => None,
            });
            before = Some(theirs);
            env.sleep(Duration::from_secs(60));
        }
        env.sleep(Duration::from_secs(1200));
        let all = tine.rest();
        assert!(all.bytes <= room, "{all:?}");
        let big = tine.history(Some("pages/big.md"));
        assert!(big.bytes > room / 2, "{big:?}");
        assert!(big.since > Some(UNIX_EPOCH), "{big:?}");
        // Nothing is missing from where the whole says: what the page has left begins with the next text, a minute later.
        let before = big.since.map(|since| since - Duration::from_secs(120));
        assert!(big.since <= all.since.map(|since| since + Duration::from_secs(90)), "{all:?}, but {big:?}");
        let said = said(env, &["/history/", "/log/"]);
        for page in PAGES {
            assert!(said.contains(&format!("- first of {page}\n")) && said.contains(&format!("- second of {page}\n")));
            assert!(tine.history(Some(page)).since < before);
        }
        tine.close();
    });
}

/// A program writes a page anew each minute, and now and then the user types on it: his texts all stand there afterwards, also
/// those of a page that he alone writes. What the program wrote takes more than half of the room all the time.
#[test]
fn what_other_programs_write_does_not_push_out_what_was_typed() {
    by_hand(|env| {
        let sizes = Sizes { history: 1 << 19, log: 1 << 17, readers: 1, ..Sizes::USUAL };
        let tine = Tine::open(env, sizes).unwrap();
        let line = |i: usize, n: usize| format!("- {:028x}\n", (i * 7919 + n) as u128 * 0x9e37_79b9_7f4a_7c15);
        let long = |n: usize| (0..512).map(|i| line(i, n)).collect::<String>();
        for n in 0..4 {
            let before = (n > 0).then(|| long(1_000_000 + n - 1));
            assert!(tine.save("pages/mine.md", before.as_deref(), &long(1_000_000 + n)));
        }
        let changed = |tine: &Tine| {
            tine.wait(|m| match m {
                Message::Changed(all) => Some(all.into_iter().map(|s| s.id).collect::<Vec<_>>()),
                _ => None,
            })
        };
        let mut typed = vec!["- begun\n".to_owned()];
        assert!(tine.save("pages/big.md", None, &typed[0]));
        env.put("/graph/pages/big.md", &long(0));
        let mut seen = changed(&tine);
        for minute in 1..90 {
            if minute % 10 == 0 {
                let text = format!("{}- typed at {minute}\n", long(minute - 1));
                assert!(tine.save_after("pages/big.md", Some(&long(minute - 1)), &text, seen));
                typed.push(text);
            } else {
                assert!(tine.logs(Entry { taken_in: seen, ..Entry::default() }));
            }
            env.put("/graph/pages/big.md", &long(minute));
            seen = changed(&tine);
            env.sleep(Duration::from_secs(60));
        }
        assert!(tine.logs(Entry { taken_in: seen, ..Entry::default() }));
        tine.close();
        let tine = Tine::open(env, Sizes { young: Duration::ZERO, ..sizes }).unwrap();
        assert!(tine.save("pages/c.md", None, "- c\n"));
        let all = tine.rest();
        assert!(all.bytes <= 1 << 19, "{all:?}");
        let texts_of = |page: &str| {
            let all = tine.versions(page).into_iter().rev();
            all.map(|v| (v.ours, tine.version(page, &v.id).unwrap())).collect::<Vec<_>>()
        };
        assert_eq!(texts_of("pages/mine.md").len(), 4);
        let big = texts_of("pages/big.md");
        assert_eq!(big.iter().filter(|t| t.0).map(|t| &t.1).collect::<Vec<_>>(), typed.iter().collect::<Vec<_>>());
        assert_eq!(big.last(), Some(&(false, long(89))), "what stands there now");
        assert!(big.len() > typed.len() + 1 && big.len() < 89, "{} texts: what there is room for", big.len());
        tine.close();
    });
}

fn long(n: usize) -> String {
    (0..512).map(|i| format!("- {:028x}\n", (i * 7919 + n) as u128 * 0x9e37_79b9_7f4a_7c15)).collect()
}
/// What has just been written there by another program is taken in.
fn is_taken_in(tine: &Tine, page: &str, text: &str) {
    tine.env.put(&format!("/graph/{page}"), text);
    let taken_in = tine.wait(|m| match m {
        Message::Changed(all) => Some(all.into_iter().map(|s| s.id).collect()),
        _ => None,
    });
    assert!(tine.logs(Entry { taken_in, ..Entry::default() }));
}

/// After some months the history is full of what was typed here. What came from the phone meanwhile is little, and stays.
#[test]
fn what_others_wrote_stays_while_it_is_little() {
    by_hand(|env| {
        let sizes = Sizes { history: 1 << 19, log: 1 << 17, readers: 1, ..Sizes::USUAL };
        let tine = Tine::open(env, sizes).unwrap();
        assert!(tine.save("pages/phone.md", None, "- begun\n"));
        (0..4).for_each(|n| is_taken_in(&tine, "pages/phone.md", &long(n)));
        for n in 100..160 {
            let before = (n > 100).then(|| long(n - 1));
            assert!(tine.save("pages/mine.md", before.as_deref(), &long(n)));
        }
        tine.close();
        let tine = Tine::open(env, Sizes { young: Duration::ZERO, ..sizes }).unwrap();
        assert!(tine.save("pages/c.md", None, "- c\n"));
        assert!(tine.rest().bytes <= 1 << 19);
        assert_eq!(texts(&tine, "pages/phone.md").len(), 5);
        assert!(texts(&tine, "pages/mine.md").len() < 60);
        tine.close();
    });
}

/// The newest text of a page is the last that a log has, also if the clock was put back before it.
#[test]
fn the_clock_was_put_back() {
    by_hand(|env| {
        let sizes = Sizes { history: 1 << 18, log: 1 << 16, readers: 1, ..Sizes::USUAL };
        let tine = Tine::open(env, sizes).unwrap();
        assert!(tine.save(A, Some(OLD), &long(1)));
        tine.close();
        env.set_clock(-86_400);
        let tine = Tine::open(env, sizes).unwrap();
        assert!(tine.save(A, Some(&long(1)), &long(2)));
        is_taken_in(&tine, A, &long(3));
        for n in 100..140 {
            let before = (n > 100).then(|| long(n - 1));
            assert!(tine.save("pages/mine.md", before.as_deref(), &long(n)));
        }
        tine.close();
        let tine = Tine::open(env, Sizes { young: Duration::ZERO, ..sizes }).unwrap();
        assert!(tine.save("pages/c.md", None, "- c\n"));
        assert!(tine.rest().bytes <= 1 << 18);
        let all = texts(&tine, A);
        assert!(all.contains(&long(3)), "{} texts", all.len());
        tine.close();
    });
}

/// Another program has written, and before that is in the log, the page is saved without it.
#[test]
fn what_is_saved_over_without_the_log() {
    by_hand(|env| {
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- one\n- two\n"));
        env.put(A_PATH, "- his\n");
        let taken_in: Vec<SightingId> = tine.wait(|m| match m {
            Message::Changed(all) => Some(all.into_iter().map(|s| s.id).collect()),
            _ => None,
        });
        let number = tine.store.loose(Errand { path: path(A), from: held("- his\n"), to: held("- mine\n") });
        assert!(tine.wait(move |m| if let Message::Finished(_, n, _) = m {
            (n == number).then_some(true)
        } else {
            None
        }));
        assert!(tine.logs(Entry { taken_in, ..Entry::default() }));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert_eq!(texts(&tine, A), ["- mine\n", "- his\n", "- one\n- two\n", OLD]);
        tine.close();
    });
}

/// The room is not enough for one text of each page: only then the last one of a page goes.
#[test]
fn far_too_little_room() {
    by_hand(|env| {
        for (room, left) in [(PAGES.len() as u64 * 4096, PAGES.len()), (5 * 4096, 5)] {
            let sizes = Sizes { history: room, ..AT_ONCE };
            let tine = Tine::open(env, sizes).unwrap();
            for page in PAGES {
                let old = env.text(&format!("/graph/{page}"));
                let new = format!("{}- {room} on {page}\n", old.clone().unwrap_or_default());
                assert!(tine.save(page, old.as_deref(), &new));
            }
            tine.close();
            let tine = Tine::open(env, sizes).unwrap();
            let all = tine.rest();
            assert_eq!((all.bytes, all.texts), (left as u64 * 4096, left as u64), "{all:?}");
            assert!(said(env, &["/history/"]).contains(&format!("- {room} on")), "the newest stay");
            tine.close();
        }
    });
}

/// The caller says what counts; here all lines do.
fn reading() -> Reading {
    Reading {
        lines: |text| text.split(|b| *b == b'\n').map(|line| line.len() as u64).collect(),
        changed: |old, new| (new.len() as u64, old.len() as u64),
        words: BTreeMap::new(),
        had: |_, text| u32::from(text.starts_with(b"- two")),
    }
}

// ---- Emptied by the user

fn unplaced(tine: &Tine, belongs_to: &str, text: &str) -> Unplaced {
    let id = tine.store.names_kept();
    Unplaced { id, belongs_to: belongs_to.into(), written_as: String::new(), text: held(text).unwrap() }
}

fn with_a_password(env: &Env) -> Option<Tine> {
    let tine = Tine::open(env, AT_ONCE)?;
    let kept = ["a", "b"].map(|name| unplaced(&tine, &format!("pages/{name}.md"), &format!("- kept {name}\n")));
    tine.store.log(Entry { kept: kept.into(), ..Entry::default() });
    if env.text(A_PATH).as_deref() == Some(OLD) {
        tine.save(A, Some(OLD), "- password\n");
        tine.save("pages/b.md", None, "- bee\n");
        tine.save("pages/b.md", Some("- bee\n"), "- bee too\n");
    }
    tine.close();
    let tine = Tine::open(env, AT_ONCE)?;
    if env.text(A_PATH).as_deref() == Some("- password\n") {
        tine.save(A, Some("- password\n"), "- nothing\n");
    }
    Some(tine)
}

fn stands(env: &Env, text: &str) -> bool {
    let files = in_drawers(env, "/").into_iter().chain(env.files("/graph/logseq/.tine-tmp"));
    // A kept text of which nobody knows the page: he finds it in the list of the kept texts.
    let all = files.filter_map(|path| env.bytes(&path)).filter(|bytes| !bytes.starts_with(b"\n\n"));
    all.into_iter().any(|bytes| bytes.windows(text.len()).any(|part| part == text.as_bytes()))
}

/// A password is taken off a page: it stands in no file of Tine's any more, whatever happened on the way, once Tine said so.
#[test]
fn emptied() {
    for page in [None, Some(A)] {
        for (home, limits) in [(Settings::ext4 as fn() -> Settings, KILLS), (Settings::plain, POWER)] {
            let run = |sim: &mut Sim| {
                graph(&sim.env(), home)?;
                let is_empty = Rc::new(RefCell::new(false));
                let done = is_empty.clone();
                sim.program("tine", move |env| {
                    let Some(tine) = with_a_password(env) else { return };
                    env.sleep(Duration::from_secs(1 + 29 * env.choose(2) as u64)); // before it is sorted in, or after
                    let result = tine.empty(page);
                    *done.borrow_mut() |= result;
                    assert!(!result || !stands(env, "password") && !stands(env, "kept a"), "it was said to be gone");
                    let left = stands(env, "- bee\n") && stands(env, "kept b");
                    let was_there = env.text("/graph/pages/b.md").as_deref() == Some("- bee too\n");
                    assert!(
                        left == page.is_some() || !result || !was_there,
                        "the other page has lost its texts, or not"
                    );
                    tine.close();
                });
                sim.run()?;
                let env = sim.env();
                if *is_empty.borrow() && stands(&env, "password") { Err("it is back".into()) } else { Ok(()) }
            };
            once(run);
            try_all(run, limits);
        }
    }
}

/// Whatever fails or dies while he empties, what comes after his wish stands: also when the wish is carried out by the next.
#[test]
fn nothing_newer_is_emptied() {
    for page in [None, Some(A)] {
        for limits in [FAULTS, KILLS, POWER] {
            let run = |sim: &mut Sim| {
                graph(&sim.env(), || Settings::ext4().troubled())?;
                let stood = Stood::default();
                let newer = stood.clone();
                sim.program("tine", move |env| {
                    let Some(tine) = Tine::open(env, AT_ONCE) else { return };
                    if env.life() == 0 && tine.save(A, Some(OLD), "- two\n") {
                        env.sleep(Duration::from_secs(1 + 29 * env.choose(2) as u64));
                        tine.empty(page);
                        if tine.save(A, Some("- two\n"), "- newer\n") {
                            newer.borrow_mut().push("- newer\n".into());
                            let kept = vec![unplaced(&tine, A, "- kept newer\n")];
                            if tine.logs(Entry { kept, ..Entry::default() }) {
                                newer.borrow_mut().push("- kept newer\n".into());
                            }
                        }
                        if env.text(A_PATH).as_deref() == Some("- newer\n") {
                            tine.save(A, Some("- newer\n"), "- newest\n");
                        }
                    }
                    tine.close();
                    let Some(tine) = Tine::open(env, AT_ONCE) else { return };
                    env.sleep(Duration::from_secs(60));
                    tine.close();
                });
                sim.run()?;
                all_stand(&sim.env(), &stood)
            };
            once(run);
            try_all(run, limits);
        }
    }
}

/// He was told that it failed, and so the next start doesn't do it behind his back.
#[test]
fn an_emptying_that_failed_is_over() {
    by_hand(|env| {
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert_eq!(tine.rest().texts, 2);
        let folder = in_drawers(env, "/history/")[0].rsplit_once('/').unwrap().0.to_owned();
        env.set_allowed(&folder, true, false).unwrap();
        assert!(!tine.empty(None), "nothing can be removed there");
        assert_eq!(in_drawers(env, "/empty-"), [""; 0]);
        env.set_allowed(&folder, true, true).unwrap();
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert_eq!(tine.rest().texts, 2);
        tine.close();
    });
}

#[test]
fn it_goes_with_the_graph() {
    by_hand(|env| {
        env.put("/home/notes/pages/a.md", OLD);
        let tine = Tine::open_at(env, "/home/notes", AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.close();
        let tine = Tine::open_at(env, "/home/notes", AT_ONCE).unwrap();
        assert_eq!(tine.rest().texts, 2);
        tine.close();
        env.rename(Path::new("/home/notes"), Path::new("/home/elsewhere"), Rename::IfFree).unwrap();
        let tine = Tine::open_at(env, "/home/elsewhere", AT_ONCE).unwrap();
        assert_eq!(tine.rest().texts, 2);
        tine.close();
    });
}

#[test]
fn old_versions_can_be_read() {
    by_hand(|env| {
        env.put(A_PATH, OLD);
        let long = "- a long line\n".repeat(800);
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        assert!(tine.save(A, Some("- two\n"), &long));
        assert!(tine.save("pages/b.md", None, "- of b\n"));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        let all = tine.versions(A);
        let texts: Vec<_> = all.iter().map(|v| (v.ours, tine.version(A, &v.id).unwrap())).collect();
        assert_eq!(texts, [(true, long.clone()), (true, "- two\n".into()), (false, OLD.into())]);
        assert!(all.iter().zip(&texts).all(|(v, (_, text))| v.len == text.len() as u64));
        assert!(all.is_sorted_by(|a, b| a.at >= b.at));
        let changed: Vec<_> = all.iter().map(|v| v.changed).collect();
        assert_eq!(changed, [Some((801, 2)), Some((2, 2)), None], "each beside the one before");
        assert_eq!(all.iter().map(|v| v.had).collect::<Vec<_>>(), [0, 1, 0]);
        assert_eq!(tine.version("pages/b.md", &all[0].id), None, "it is of another page");
        tine.close();

        // three pages of the drive for the long text, one for the other: of each page the newest is left
        let tine = Tine::open(env, Sizes { history: 4 * 4096, ..AT_ONCE }).unwrap();
        assert!(tine.save("pages/b.md", Some("- of b\n"), "- of b too\n"));
        tine.close();
        let tine = Tine::open(env, Sizes { history: 4 * 4096, ..AT_ONCE }).unwrap();
        tine.rest();
        assert_eq!(tine.version(A, &all[0].id), Some(long.clone()), "the newest is known by the same name");
        assert_eq!(tine.version(A, &all[1].id), None);
        tine.close();
    });
}

/// A sync service brings the page of a device that was off for weeks: is it word for word an older text, what Tine wrote after
/// it went. The logs know nothing of it any more.
#[test]
fn an_older_text_comes_back() {
    fn words(_: &FilePath, text: &[u8]) -> Words {
        let mut all = Words::new();
        let words = std::str::from_utf8(text).unwrap().split_whitespace().filter(|w| *w != "-");
        words.for_each(|word| *all.entry(word.into()).or_default() += 1);
        all
    }
    let asks = |tine: &Tine, holds: &str, gone: Option<&[(&str, u32)]>| -> Vec<(String, u32)> {
        let gone = gone.map(|gone| gone.iter().map(|(word, n)| ((*word).to_owned(), *n)).collect());
        let of = |page: &str| Older { path: path(page), holds: held(holds).unwrap(), gone: gone.clone() };
        let ticket = tine.store.took_back(vec![of(A), of("pages/b.md"), of("pages/none.md")], words);
        let all = tine.wait(move |m| match m {
            Message::TookBack(t, all) if t == ticket => Some(all),
            _ => None,
        });
        assert_eq!(all[1..], [Some(Words::new()), Some(Words::new())]);
        all.into_iter().flatten().flatten().collect()
    };
    let some = |all: &[(&str, u32)]| all.iter().map(|(word, n)| ((*word).to_owned(), *n)).collect::<Vec<_>>();
    by_hand(move |env| {
        let texts =
            ["- one\n", "- one two\n", "- one two two his\n", "- one two two his three\n", "- two two his three\n"];
        env.put(A_PATH, texts[0]);
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(texts[0]), texts[1]));
        assert!(tine.save("pages/b.md", None, "- else\n"));
        tine.close();
        env.put(A_PATH, texts[2]); // another program has written two words
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(texts[2]), texts[3]));
        assert!(tine.save(A, Some(texts[3]), texts[4]));
        // at once, and answered once the logs are sorted
        assert_eq!(asks(&tine, texts[0], Some(&[("two", 2), ("three", 1), ("never", 1)])), some(&[("two", 2)]));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert_eq!(asks(&tine, texts[0], None), some(&[("three", 1), ("two", 2)]), "not what is his");
        assert_eq!(asks(&tine, texts[1], None), some(&[("three", 1)]), "he wrote the second two");
        assert_eq!(asks(&tine, texts[4], None), [], "it is the newest");
        assert_eq!(asks(&tine, "- one \n", None), [], "not word for word");
        // noted, so the next start is silent
        assert!(tine.logs(Entry { seen: vec![(path(A), held(texts[0]))], ..Entry::default() }));
        assert!(tine.save("pages/c.md", None, "- c\n"));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert_eq!(asks(&tine, texts[0], None), []);
        let newest = &tine.versions(A)[0];
        assert_eq!((newest.ours, tine.version(A, &newest.id).as_deref()), (false, Some(texts[0])));
        tine.close();
    });
}

/// A page renamed, as Tine does it: the new file first.
fn rename(tine: &Tine, from: &str, to: &str, text: &str) -> bool {
    let errands = vec![
        Errand { path: path(to), from: None, to: held(text) },
        Errand { path: path(from), from: held(text), to: None },
    ];
    let moved = vec![(path(from), path(to))];
    let Logging { errands, .. } = tine.store.log(Entry { errands, moved, ..Entry::default() });
    let last = errands[1];
    tine.wait(move |m| matches!(m, Message::Finished(_, n, _) if n == last).then_some(true))
}

fn texts(tine: &Tine, page: &str) -> Vec<String> {
    tine.versions(page).iter().map(|v| tine.version(page, &v.id).unwrap()).collect()
}

#[test]
fn it_goes_along_when_a_page_is_renamed() {
    by_hand(|env| {
        const B: &str = "pages/b.md";
        env.put(A_PATH, OLD);
        // in the history before it is renamed
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert!(rename(&tine, A, B, "- two\n"));
        assert!(tine.save(B, Some("- two\n"), "- three\n"));
        // another page gets the name that is free now
        assert!(tine.save(A, None, "- new\n"));
        let of_b = ["- three\n", "- two\n", OLD];
        assert_eq!(texts(&tine, B), of_b, "as the log says it");
        assert_eq!(texts(&tine, A), ["- new\n"]);
        tine.close();
        for _ in 0..2 {
            let tine = Tine::open(env, AT_ONCE).unwrap();
            tine.rest();
            assert_eq!(texts(&tine, B), of_b, "in the history");
            assert_eq!(texts(&tine, A), ["- new\n"]);
            tine.close();
        }
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.empty(Some(B)));
        assert_eq!(texts(&tine, B), [""; 0]);
        let said = said(env, &["/history/", "/log/"]);
        assert!(!said.contains(OLD) && !said.contains("- two\n") && said.contains("- new\n"), "{said}");
        tine.close();
    });
}

/// Two files whose names differ in capitals only: each has its own past, whatever becomes of the other.
#[test]
fn files_beside_each_other_have_their_own() {
    const B: &str = "pages/b.md";
    const LARGE: &str = "pages/A.md";
    by_hand(|env| {
        env.put(A_PATH, OLD);
        env.put("/graph/pages/A.md", "- large\n");
        let of_large = ["- large two\n", "- large\n"];
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n") && tine.save(LARGE, Some("- large\n"), of_large[0]));
        tine.close();
        // Before either is asked for: it is known from the folder alone.
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert_eq!(texts(&tine, LARGE), of_large);
        assert_eq!(texts(&tine, A), ["- two\n", OLD]);
        // Both have gone from their names by the time the log is sorted in.
        assert!(rename(&tine, A, B, "- two\n") && rename(&tine, LARGE, "pages/c.md", of_large[0]));
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert_eq!(texts(&tine, B), ["- two\n", OLD]);
        assert_eq!(texts(&tine, "pages/c.md"), of_large);
        assert!(tine.empty(Some(B)));
        assert_eq!(texts(&tine, "pages/c.md"), of_large);
        tine.close();
    });
}

/// Another program changes the capitals of a page: it keeps its past, also when it is renamed or emptied then.
#[test]
fn a_page_spelled_anew_keeps_its_own() {
    const LARGE: &str = "pages/A.md";
    by_hand(|env| {
        env.put(A_PATH, OLD);
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.close();
        Tine::open(env, AT_ONCE).map(|tine| (tine.rest(), tine.close())).unwrap();
        move_file(env, A_PATH, "/graph/pages/A.md");
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert_eq!(texts(&tine, LARGE), ["- two\n", OLD]);
        assert!(rename(&tine, LARGE, "pages/b.md", "- two\n"));
        assert_eq!(texts(&tine, "pages/b.md"), ["- two\n", OLD]);
        tine.close();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert_eq!(texts(&tine, "pages/b.md"), ["- two\n", OLD]);
        assert!(tine.empty(Some("pages/b.md")));
        assert!(!said(env, &["/history/", "/log/"]).contains("- two\n"));
        tine.close();
    });
}

/// The files of the history did not always say under which spelling a text stood: then each line says it by its path.
#[test]
fn what_two_shared_is_told_apart() {
    const LARGE: &str = "pages/A.md";
    by_hand(|env| {
        env.put(A_PATH, OLD);
        let of_large = ["- larger\n", "- large\n"];
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        // Other capitals only: the same file, so first there is none (M6).
        let errands = vec![
            Errand { path: path(A), from: held("- two\n"), to: None },
            Errand { path: path(LARGE), from: None, to: held("- two\n") },
        ];
        let moved = vec![(path(A), path(LARGE))];
        let last = tine.store.log(Entry { errands, moved, ..Entry::default() }).errands[1];
        assert!(tine.wait(move |m| matches!(m, Message::Finished(_, n, _) if n == last).then_some(true)));
        assert!(tine.save(LARGE, Some("- two\n"), "- large\n") && tine.save(LARGE, Some("- large\n"), of_large[0]));
        tine.close();
        Tine::open(env, AT_ONCE).map(|tine| (tine.rest(), tine.close())).unwrap();
        let shared = in_drawers(env, "/history/").into_iter().find(|path| path.contains("-s")).unwrap();
        move_file(env, &shared, &format!("{}.texts", shared.split_once("-s").unwrap().0));
        assert_eq!(in_drawers(env, "/history/").iter().filter(|path| path.contains("-s")).count(), 0);
        env.put(A_PATH, "- small\n");
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert_eq!(texts(&tine, LARGE), of_large);
        assert_eq!(texts(&tine, A), ["- two\n", OLD]);
        assert!(tine.empty(Some(A)));
        assert_eq!(texts(&tine, A), [""; 0]);
        assert_eq!(texts(&tine, LARGE), of_large);
        tine.close();
    });
}

fn move_file(env: &Env, from: &str, to: &str) {
    env.rename(Path::new(from), Path::new(to), sim_world::Rename::Over).unwrap();
}

/// The pages change their names in turn, and each hand-over dies somewhere: no text comes to the other page.
#[test]
fn renamed_and_killed_on_the_way() {
    const B: &str = "pages/b.md";
    const C: &str = "pages/c.md";
    let run = |sim: &mut Sim| {
        graph(&sim.env(), Settings::ext4)?;
        // `None`: it died before all was renamed
        let seen: Rc<RefCell<Option<[Vec<String>; 2]>>> = Rc::default();
        let of_program = seen.clone();
        sim.program("tine", move |env| {
            if env.life() == 0 {
                let Some(tine) = Tine::open(env, AT_ONCE) else { return };
                assert!(tine.save(A, Some(OLD), "- of a\n"));
                assert!(tine.save(B, None, "- of b\n"));
                assert!(rename(&tine, A, C, "- of a\n"));
                assert!(rename(&tine, B, A, "- of b\n"));
                *of_program.borrow_mut() = Some(Default::default());
                tine.close();
            }
            let Some(tine) = Tine::open(env, AT_ONCE) else { return };
            tine.rest();
            if of_program.borrow().is_some() {
                *of_program.borrow_mut() = Some([texts(&tine, C), texts(&tine, A)]);
            }
            tine.close();
        });
        sim.run()?;
        match seen.take() {
            Some([of_a, of_b]) if of_a != ["- of a\n", OLD] || of_b != ["- of b\n"] => {
                Err(format!("{of_a:?} {of_b:?}"))
            }
            _ => Ok(()),
        }
    };
    once(run);
    try_all(run, KILLS);
}

/// The kept texts (name, text) as they are listed.
fn kept(tine: &Tine) -> Vec<(String, String)> {
    let ticket = tine.store.kept();
    let all = tine.wait(move |m| if let Message::KeptTexts(t, all) = m { (t == ticket).then_some(all) } else { None });
    all.into_iter().map(|k| (k.what.belongs_to, String::from_utf8(k.what.text.to_vec()).unwrap())).collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(name, text)| ((*name).into(), (*text).into())).collect()
}

/// They belong to a page, not to a name: whoever empties the page that has the name now leaves those of the one that had it.
#[test]
fn kept_texts_go_along_with_their_page() {
    let keeps = |tine: &Tine, name: &str, text: &str| {
        let kept = vec![unplaced(tine, name, text)];
        assert!(tine.logs(Entry { kept, ..Entry::default() }));
    };
    by_hand(move |env| {
        let tine = Tine::open(env, AT_ONCE).unwrap();
        keeps(&tine, A, "- of the first\n\n- all of it\n");
        keeps(&tine, "other", "- else\n");
        env.sleep(Duration::from_secs(100));
        tine.store.renamed(&pairs(&[(A, "other"), ("other", "third")]));
        keeps(&tine, A, "- of the second\n");
        let first = ("other", "- of the first\n\n- all of it\n");
        assert_eq!(kept(&tine), pairs(&[first, ("third", "- else\n"), (A, "- of the second\n")]));
        assert!(tine.empty(Some(A)));
        assert_eq!(kept(&tine), pairs(&[first, ("third", "- else\n")]));
        // what can't be written now is made good before anything is emptied
        keeps(&tine, A, "- of the third\n");
        env.set("/", |s| s.space = Some(0));
        tine.store.renamed(&pairs(&[(A, "fourth")]));
        assert_eq!(kept(&tine).last(), pairs(&[(A, "- of the third\n")]).last());
        assert!(!tine.empty(Some(A)));
        env.set("/", |s| s.space = None);
        tine.wait(|m| matches!(m, Message::LogStuck(None)).then_some(()));
        assert!(tine.empty(Some(A)));
        assert_eq!(kept(&tine).last(), pairs(&[("fourth", "- of the third\n")]).last());
        tine.close();
    });
    // it is there once and whole, wherever it dies
    let run = move |sim: &mut Sim| {
        graph(&sim.env(), || Settings::ext4().troubled())?;
        sim.program("tine", move |env| {
            let Some(tine) = Tine::open(env, AT_ONCE) else { return };
            if env.life() == 0 {
                let kept = vec![unplaced(&tine, A, "- kept\n")];
                if tine.logs(Entry { kept, ..Entry::default() }) {
                    env.put("/graph/is-kept", "");
                }
                tine.store.renamed(&pairs(&[(A, "other")]));
            }
            tine.close();
            if env.life() == 0 && env.text("/graph/is-kept").is_none() {
                return;
            }
            let Some(tine) = Tine::open(env, AT_ONCE) else { return };
            let ticket = tine.store.kept();
            let all = tine.wait(move |m| match m {
                Message::KeptTexts(t, all) if t == ticket => Some(Some(all)),
                Message::Failed(t, _) if t == ticket => Some(None),
                _ => None,
            });
            tine.close();
            if let (Some(all), Some(_)) = (all, env.text("/graph/is-kept")) {
                let all: Vec<_> = all.iter().map(|k| (&*k.what.belongs_to, &k.what.text[..])).collect();
                assert!(matches!(all[..], [(A | "other", b"- kept\n")]), "{all:?}");
            }
        });
        sim.run()
    };
    once(run);
    try_all(run, KILLS);
    try_all(run, POWER);
}

#[test]
fn what_was_to_be_emptied_is_emptied_by_the_next() {
    by_hand(|env| {
        env.put(A_PATH, OLD);
        let tine = Tine::open(env, AT_ONCE).unwrap();
        assert!(tine.save(A, Some(OLD), "- two\n"));
        tine.store.empty(Some(&path(A)), A);
        tine.close();
        assert!(said(env, &["/history/", "/log/"]).contains(OLD), "there was no time for it");
        let tine = Tine::open(env, AT_ONCE).unwrap();
        env.sleep(Duration::from_secs(60));
        assert!(!said(env, &["/history/", "/log/"]).contains(OLD));
        assert_eq!(in_drawers(env, "/empty-"), [""; 0]);
        tine.close();
    });
}

/// What Tine decides by stands in the logs and among the kept texts, and the bound of the history doesn't touch those.
#[test]
fn no_room_at_all_costs_only_what_one_looks_up() {
    const NONE: Sizes = Sizes { history: 0, ..SMALL };
    by_hand(|env| {
        env.put(A_PATH, OLD);
        let tine = Tine::open(env, NONE).unwrap();
        assert!(tine.save(A, Some(OLD), "- long ago\n"));
        let kept = vec![unplaced(&tine, "a", "- unsaved\n")];
        tine.store.log(Entry { kept, ..Entry::default() });
        tine.close();
        env.sleep(Duration::from_secs(700));
        let tine = Tine::open(env, NONE).unwrap();
        assert!(tine.save(A, Some("- long ago\n"), "- now\n"));
        assert_eq!(tine.rest().bytes, 0);
        tine.close();

        let (sender, news) = channel::<Message>();
        let (store, opened) = open_in(env.clone(), Path::new(GRAPH), Path::new(DRAWERS), false, sender, NONE).unwrap();
        let versions: Vec<_> = opened.versions.iter().map(|v| v.holds.clone()).collect();
        assert_eq!(versions, [held("- long ago\n"), held("- now\n")], "the last one, and what it was before");
        let tine = Tine { env: env.clone(), store, news: Rc::new(news) };
        let ticket = tine.store.kept();
        let kept = tine.wait(move |m| match m {
            Message::KeptTexts(t, all) if t == ticket => Some(all),
            _ => None,
        });
        assert_eq!(kept.len(), 1);
        tine.close();
    });
}

/// One text more is kept, and the others are not read again: they are the same bytes in memory.
#[test]
fn a_kept_text_is_read_once() {
    by_hand(|env| {
        let tine = Tine::open(env, SMALL).unwrap();
        let keeps = |name: &str| {
            let kept = vec![unplaced(&tine, name, "- unsaved\n")];
            tine.store.log(Entry { kept, ..Entry::default() });
            let ticket = tine.store.kept();
            tine.wait(move |m| match m {
                Message::KeptTexts(t, all) if t == ticket => Some(all),
                _ => None,
            })
        };
        let before = keeps("a");
        env.sleep(Duration::from_secs(60));
        let now = keeps("b");
        assert_eq!((before.len(), now.len()), (1, 2));
        assert!(std::sync::Arc::ptr_eq(&before[0].what.text, &now[0].what.text));
        assert!(now[0].age >= before[0].age + Duration::from_secs(60) && now[1].age < Duration::from_secs(60));
        // whoever writes into its file is read again
        let file = in_drawers(env, "/kept/").into_iter().min().unwrap();
        env.put(&file, "a\n\n- by hand\n");
        assert_eq!(keeps("c")[0].what.text[..], *b"- by hand\n");
        tine.close();
    });
}

/// A whole line that nobody can read, because the text beside it is damaged, costs only itself: its log is sorted into the
/// history but stays, with the text beside it, until everything is to go.
#[test]
fn a_damaged_log_stays_until_all_is_to_go() {
    by_hand(|env| {
        let big = "- big\n".repeat(50_000);
        env.put(A_PATH, OLD);
        let tine = Tine::open(env, SMALL).unwrap();
        assert!(tine.save(A, Some(OLD), &big));
        assert!(tine.save("pages/b.md", None, "- after\n"));
        tine.close();
        let parts: Vec<_> = in_drawers(env, "/log/").into_iter().filter(|f| f.ends_with(".part")).collect();
        assert!(!parts.is_empty());
        for part in &parts {
            env.edit_for_good(part, |text| text[..text.len() - 1].into());
        }
        let there = |env: &Env| parts.iter().filter(|p| env.bytes(p).is_some()).count();
        let damaged = |env: &Env| in_drawers(env, "/log/").iter().filter(|f| f.ends_with(".damaged")).count();
        let tine = Tine::open(env, AT_ONCE).unwrap();
        tine.rest();
        assert!(said(env, &["/history/"]).contains("- after"));
        assert_eq!((damaged(env), there(env)), (1, parts.len()));
        assert!(tine.empty(None));
        tine.rest();
        assert_eq!((damaged(env), there(env)), (0, 0));
        tine.close();
    });
}
