//! Another program deletes the file of a page that has long been saved, or writes there what Tine cannot write back (chapter
//! 12, "Kept"): the text is in the list of kept texts, once, also after a start, and whenever Tine ended.
use authority::{Cursor, Expects, Given, MayChange, Message, News, Reason, Type, What, Who, Wish};
use rules::{Run, Spot};
use sim_world::*;
use std::time::Duration;
use world::Tine;

mod world;

const A: &str = "/graph/pages/a.md";
const SECOND: Duration = Duration::from_secs(1);

fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    tine.until(|t| t.env.elapsed() >= end);
}

fn kept(tine: &mut Tine) -> Vec<(String, String)> {
    let sender = tine.authority.connect().sender;
    tine.heard.clear();
    tine.takes(Message::KeptTexts { sender });
    passes(tine, SECOND);
    let last = |t: &Tine| {
        t.heard.iter().rev().find_map(|(_, news)| match news {
            News::Kept(texts) => Some(texts.iter().map(|t| (t.name.clone(), t.text.clone())).collect()),
            _ => None,
        })
    };
    last(tine).expect("the list was asked for")
}

fn ends(mut tine: Tine, is_closed: bool) {
    if is_closed {
        tine.takes(Message::Close { patience: Duration::from_secs(3600) });
        tine.until(|t| t.closed.is_some());
    }
    let env = tine.env.clone();
    drop(tine); // whatever was not handed in is gone with it
    env.sleep(SECOND);
}

/// Its bytes, not through a temporary file.
fn writes(env: &Env, bytes: &[u8]) {
    let how = Open { write: true, make: Make::IfMissing, empty: true, follow: true };
    let file = env.open(A.as_ref(), how).unwrap();
    env.append(&file, bytes).unwrap();
}

/// What another program leaves in the place of `- one`, `- typed`: `None`, no file.
type His = Option<&'static [u8]>;

/// `after`: when Tine ends, since that; `None`: it had ended before. `age`: how long the text had been saved.
fn overwritten(his: His, after: Option<Duration>, is_closed: bool, age: Duration) {
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n");
        env.put("/graph/pages/b.md", "- other\n");
        sim.limits.steps = 80_000;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            tine.asks_for("typed");
            tine.until(|t| t.env.text(A).is_some_and(|text| text.contains("typed")));
            passes(&mut tine, age);
            let comes = || match his {
                Some(his) => writes(env, his),
                None => env.remove(A.as_ref()).unwrap(),
            };
            match after {
                Some(after) => {
                    comes();
                    passes(&mut tine, after);
                    ends(tine, is_closed);
                }
                None => {
                    ends(tine, is_closed);
                    comes();
                }
            }
            for start in 1..4 {
                let mut tine = Tine::open(env).unwrap();
                passes(&mut tine, 12 * SECOND);
                assert_eq!(kept(&mut tine), [("a".into(), "- one\n- typed\n".into())], "start {start}");
                assert_eq!(env.bytes(A).as_deref(), his, "his file");
                ends(tine, true);
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        let his = his.map(String::from_utf8_lossy);
        panic!("{his:?}, ended {after:?} after it, closed: {is_closed}, {age:?} old: {failure}");
    }
}

fn whenever_tine_ends(his: His) {
    for after in [0, 50, 400, 3000, 5200, 5600, 7000, 20_000].map(Duration::from_millis) {
        for is_closed in [true, false] {
            overwritten(his, Some(after), is_closed, SECOND);
        }
    }
    overwritten(his, None, true, SECOND);
    overwritten(his, None, false, SECOND);
    overwritten(his, Some(20 * SECOND), true, 900 * SECOND);
    overwritten(his, Some(20 * SECOND), false, 900 * SECOND);
    overwritten(his, None, true, 900 * SECOND);
}

#[test]
fn the_text_of_a_deleted_file_is_kept() {
    whenever_tine_ends(None);
}

/// T14: such a page is not written any more.
#[test]
fn a_text_under_one_that_tine_cannot_write_back_is_kept() {
    whenever_tine_ends(Some(b"- caf\xe9\n"));
    whenever_tine_ends(Some(b"<<<<<<< HEAD\n- one\n=======\n- two\n>>>>>>> b\n"));
}

/// Another program has the old file open while it is saved here, and writes into it what is no text: that stays as it is.
#[test]
fn bytes_in_a_swapped_out_file_are_kept_as_they_are() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n");
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let how = Open { write: true, make: Make::No, empty: false, follow: true };
            let his = env.open(A.as_ref(), how).unwrap();
            tine.asks_for("typed");
            tine.until(|t| t.env.text(A).is_some_and(|text| text.contains("typed")));
            env.append(&his, b"- caf\xe9\n").unwrap();
            passes(&mut tine, 30 * SECOND);
            assert_eq!(env.bytes(A).unwrap(), b"- one\n- typed\n");
            let files = env.files("/home/drawers");
            let kept = files.iter().filter(|f| f.contains("/kept/"));
            let all: Vec<u8> = kept.flat_map(|f| env.bytes(f).unwrap()).collect();
            assert!(all.windows(5).any(|w| w == b"caf\xe9\n"), "{files:?}");
            ends(tine, true);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// A page whose file cannot be read takes no letters; those that come all the same are kept, also if the file then turns out
/// to be none that Tine can write back.
#[test]
fn what_is_typed_before_such_a_file_was_read_is_kept() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "");
        writes(&env, b"- caf\xe9\n");
        env.set_allowed(A, false, false).map_err(|e| e.to_string())?;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            let snapshot = tine.authority.snapshot();
            let page = snapshot.pages.iter().find(|p| p.name == "a").unwrap();
            let spot = Spot { page: page.id, block: page.head().id, behind: None };
            let what = What::Type(Type { spot, text: "typed".into(), instead_of: None });
            let hello = tine.authority.connect();
            let stamps = Run::none_of(hello.writer);
            let (time, cursor) = (world::time(env).moment, Cursor::Stays);
            let given = Given { time, stamps, cursor, within: None, composition: None, pressed: None, links: vec![] };
            let wish = Wish {
                what,
                given,
                from: Who::Me,
                because_of: None,
                expects: Expects::Nothing,
                may_change: MayChange::Everything,
            };
            tine.takes(Message::Submit { sender: hello.sender, number: 1, wish });
            passes(&mut tine, 3 * SECOND);
            assert!(
                tine.heard
                    .iter()
                    .any(|(_, news)| matches!(news, News::Refused(r) if matches!(r.reason, Reason::ReadOnly(..)))),
                "{:?}",
                tine.heard
            );
            env.set_allowed(A, true, true).unwrap();
            passes(&mut tine, 10 * SECOND);
            assert_eq!(kept(&mut tine), [("a".into(), "typed".into())]);
            ends(tine, true);
            assert_eq!(env.bytes(A).as_deref(), Some(&b"- caf\xe9\n"[..]));
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}
