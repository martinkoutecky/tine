//! Another program brings a file at any moment while Tine opens the graph, and somebody comes to the front of its window
//! meanwhile: soon there is a page with its text.
//!
//! `TIMES=20` makes twenty times as many runs.
use authority::{Add, Message, News, What};
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use store::Sizes;
use world::{SIZES, Tine};

mod world;

const NEW: &str = "/graph/pages/new.md";
const TEXT: &str = "- flowers\n";
const MS: Duration = Duration::from_millis(1);

/// What the other program does, some milliseconds after the start.
type Brings = fn(&Env) -> std::io::Result<()>;

fn writes(env: &Env) -> std::io::Result<()> {
    actors::syncthing(env, Path::new(NEW), None, Some(TEXT))
}
fn writes_in_place(env: &Env) -> std::io::Result<()> {
    env.put(NEW, "");
    env.pause();
    env.put(NEW, TEXT);
    Ok(())
}
/// As most programs do: the file is empty as long as they are at it.
fn writes_slowly(env: &Env) -> std::io::Result<()> {
    let how = Open { write: true, make: Make::IfMissing, empty: true, follow: true };
    let file = env.open(Path::new(NEW), how)?;
    env.sleep(MS * 20 * env.choose(5) as u32);
    write_all(env, &file, 0, TEXT.as_bytes())
}
/// Gone for a moment, as when an editor saves by way of a backup. Tine once heard "it is there", "it is gone", and then its
/// text, and took the page for one that is gone.
fn writes_twice(env: &Env) -> std::io::Result<()> {
    writes(env)?;
    env.sleep(MS * 50 * env.choose(5) as u32);
    env.remove(Path::new(NEW))?;
    env.sleep(MS * 50 * env.choose(5) as u32);
    writes(env)
}

/// A failure is told as it was found: made smaller, it would only be a thread that never went on.
fn becomes_a_page(brings: Brings, laggards: bool) {
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        for page in ["a", "b", "c"] {
            env.put(&format!("/graph/pages/{page}.md"), "- soup\n");
        }
        sim.limits.laggards = laggards;
        sim.limits.steps = 40_000;
        sim.other("files", move |env| {
            env.sleep(MS * 100 * env.choose(4) as u32);
            brings(env).unwrap();
        });
        sim.program("tine", move |env| {
            let mut tine = Tine::open_as(env, false, Sizes { readers: 3, ..SIZES }).unwrap();
            let in_front = env.elapsed() + MS * 100 * env.choose(4) as u32;
            tine.until(|t| t.env.elapsed() >= in_front);
            let sender = tine.authority.connect().sender;
            tine.takes(Message::InFront { sender, front: true });
            let text = |t: &Tine| {
                let snapshot = t.authority.snapshot();
                let page = snapshot.pages.iter().find(|p| p.name == "new").map(|p| p.id);
                page.and_then(|page| t.authority.text_of(page))
            };
            tine.until_or_late(laggards, |t| text(t).as_deref() == Some(TEXT));
            assert_eq!(text(&tine).as_deref(), Some(TEXT));
        });
        sim.run()
    };
    let times: u64 = std::env::var("TIMES").map_or(1, |t| t.parse().unwrap());
    if let Some(seed) = (0..500 * times).find(|seed| by_chance(&run, *seed..seed + 1).is_some()) {
        panic!("{}", story_of(&run, seed));
    }
}

impl Tine {
    /// Ten seconds are enough, or an hour if any thread may stand still for any time.
    fn until_or_late(&mut self, laggards: bool, is_so: impl Fn(&Self) -> bool) {
        let late = self.env.elapsed() + Duration::from_secs(if laggards { 3600 } else { 10 });
        self.until(|t| t.env.elapsed() >= late || laggards && is_so(t));
    }
}

/// The core hears "gone" between "came" and the text, whoever is to blame. What is written on the page by then goes into the
/// file beside what stands there.
fn is_written_on(after: Duration) {
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- soup\n");
        sim.limits.steps = 40_000;
        sim.other("files", |env| {
            env.sleep(MS * 500);
            writes(env).unwrap();
        });
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            loop {
                let message = tine.next();
                let came = matches!(&message, Message::Store(store::Message::Listed { came, .. }) if !came.is_empty());
                tine.takes(message);
                if came {
                    break;
                }
            }
            let went = vec![store::FilePath::new("pages/new.md").unwrap()];
            tine.takes(Message::Store(store::Message::Listed { came: vec![], went, touched: vec![] }));
            let at = env.elapsed() + after;
            tine.until(|t| t.env.elapsed() >= at);
            let snapshot = tine.authority.snapshot();
            let page = snapshot.pages.iter().find(|p| p.name == "new").unwrap().id;
            tine.asks(What::Add(Add { page, place: None, text: "- stones".into(), author: None, sent: None }));
            let end = env.elapsed() + Duration::from_secs(20);
            tine.until(|t| t.env.elapsed() >= end);
            let mut lines: Vec<String> = env.text(NEW).unwrap().lines().map(String::from).collect();
            lines.sort();
            assert_eq!(lines, ["- flowers", "- stones"]);
        });
        sim.run()
    };
    if let Some(failure) = by_chance(&run, 0..100) {
        panic!("{after:?}: {failure}");
    }
}

/// S012: somebody adds to a page that has no file while another program begins it. Both stand in the file soon, and he hears
/// it.
fn both_begin_it(brings: Brings, laggards: bool) {
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- soup\n");
        sim.limits.laggards = laggards;
        sim.limits.steps = 40_000;
        sim.other("files", move |env| {
            env.sleep(MS * 50 * env.choose(8) as u32);
            brings(env).unwrap();
        });
        sim.program("tine", move |env| {
            let mut tine = Tine::open_as(env, false, Sizes { readers: 3, ..SIZES }).unwrap();
            let sender = tine.authority.connect_command().sender;
            let at = env.elapsed() + MS * 50 * env.choose(8) as u32;
            tine.until(|t| t.env.elapsed() >= at);
            tine.takes(Message::PageOf { sender, name: "new".into() });
            let named = |t: &Tine| {
                t.heard.iter().find_map(|h| if let News::Named { page, .. } = h.1 { Some(page) } else { None })
            };
            tine.until(|t| named(t).is_some());
            let page = named(&tine).unwrap();
            tine.asks(What::Add(Add { page, place: None, text: "- stones".into(), author: None, sent: None }));
            let lines = |t: &Tine| {
                let mut lines: Vec<String> = t.env.text(NEW).unwrap_or_default().lines().map(String::from).collect();
                lines.sort();
                lines
            };
            tine.until_or_late(laggards, |t| lines(t) == ["- flowers", "- stones"]);
            let heard: Vec<_> = tine.heard.iter().filter(|h| matches!(h.1, News::InFiles { .. })).collect();
            assert_eq!(lines(&tine), ["- flowers", "- stones"], "{heard:?}");
            assert!(laggards || matches!(heard[..], [(_, News::InFiles { all: true, .. })]), "{heard:?}");
        });
        sim.run()
    };
    let times: u64 = std::env::var("TIMES").map_or(1, |t| t.parse().unwrap());
    if let Some(seed) = (0..500 * times).find(|seed| by_chance(&run, *seed..seed + 1).is_some()) {
        panic!("{}", story_of(&run, seed));
    }
}

#[test]
fn both_begin_a_page() {
    [false, true].into_iter().for_each(|laggards| both_begin_it(writes, laggards));
}
#[test]
fn both_begin_a_page_and_he_writes_in_place() {
    [false, true].into_iter().for_each(|laggards| both_begin_it(writes_in_place, laggards));
}

#[test]
fn both_begin_a_page_and_he_writes_slowly() {
    [false, true].into_iter().for_each(|laggards| both_begin_it(writes_slowly, laggards));
}

#[test]
fn what_is_written_before_its_text_is_known_stands_beside_it() {
    [0, 5, 50, 1000, 10_000].into_iter().for_each(|after| is_written_on(MS * after));
}

#[test]
fn a_file_that_comes_while_tine_starts() {
    [false, true].into_iter().for_each(|laggards| becomes_a_page(writes, laggards));
}
#[test]
fn a_file_written_in_place_while_tine_starts() {
    [false, true].into_iter().for_each(|laggards| becomes_a_page(writes_in_place, laggards));
}
#[test]
fn a_file_that_comes_twice_while_tine_starts() {
    [false, true].into_iter().for_each(|laggards| becomes_a_page(writes_twice, laggards));
}
