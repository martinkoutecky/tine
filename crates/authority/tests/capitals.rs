//! Another program changes only the capitals of a file's name (M6, S083's neighbour): that makes no second page, no second
//! copy of any text, and nobody is told that a page is gone; also not after the next start. That holds where the drive takes
//! both for one name. Where it tells them apart, one file goes and another comes, and there it does not hold yet (S50).
use authority::{Add, Message, News, PageId, What};
use page::name_key;
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use world::Tine;

mod world;

const A: &str = "/graph/pages/ada.md";
const OTHER: &str = "/graph/pages/Ada.md";
const SECOND: Duration = Duration::from_secs(1);

fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    tine.until(|t| t.env.elapsed() >= end);
}

/// The page called so, whatever its capitals. There is one with a file, and one file.
fn the_page(tine: &Tine) -> PageId {
    let snapshot = tine.authority.snapshot();
    let pages: Vec<_> = snapshot.pages.iter().filter(|p| name_key(&p.name) == "ada" && p.file.is_some()).collect();
    let names: Vec<_> = pages.iter().map(|p| p.name.clone()).collect();
    assert_eq!(pages.len(), 1, "pages {names:?}");
    let listed: Vec<String> = tine.env.list(Path::new("/graph/pages")).unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(listed.len(), 1, "files {listed:?}");
    pages[0].id
}

fn is_calm(tine: &Tine) {
    let kept: Vec<String> = tine.env.files("/home").into_iter().filter(|f| f.contains("/kept/")).collect();
    assert!(kept.is_empty() && tine.authority.standing().kept_texts == 0, "{kept:?}");
    let mut told = Vec::new();
    for (_, news) in &tine.heard {
        if let News::Accepted(news) = news {
            told.extend(&news.told);
        }
    }
    assert!(told.is_empty(), "{told:?}");
}

/// `typed`: when something is typed on the page, in milliseconds before or after the change.
fn changes_capitals(drive: fn() -> Settings, typed: Option<i64>) {
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", drive()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        sim.limits.steps = 60_000;
        sim.other("files", |env| {
            env.sleep(5 * SECOND);
            env.rename(A.as_ref(), OTHER.as_ref(), Rename::Over).unwrap();
        });
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| !t.authority.snapshot().reading);
            let window = tine.authority.connect().sender;
            let page = the_page(&tine);
            tine.takes(Message::Listen { sender: window, pages: vec![page] });
            if let Some(typed) = typed {
                let at = Duration::from_millis((5000 + typed) as u64);
                tine.until(|t| t.env.elapsed() >= at);
                tine.asks(What::Add(Add { page, place: None, text: "- typed".into(), author: None, sent: None }));
            }
            passes(&mut tine, 40 * SECOND);
            assert_eq!(the_page(&tine), page, "the window shows a page that is gone");
            ends(tine, typed);
            env.sleep(SECOND); // the lock is free when the last thread has ended
            let mut tine = Tine::open(env).unwrap();
            passes(&mut tine, 40 * SECOND);
            the_page(&tine);
            ends(tine, typed);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("typed {typed:?}: {failure}");
    }
}

fn ends(mut tine: Tine, typed: Option<i64>) {
    let text = tine.authority.text_of(the_page(&tine)).unwrap();
    assert_eq!(text, if typed.is_some() { "- one\n- two\n- typed\n" } else { "- one\n- two\n" });
    is_calm(&tine);
    tine.takes(Message::Close { patience: Duration::from_secs(3600) });
    tine.until(|t| t.closed.is_some());
    assert_eq!(tine.env.text(OTHER).or(tine.env.text(A)).unwrap(), text);
}

fn on(drive: fn() -> Settings) {
    for typed in [None, Some(-3000), Some(-400), Some(-100), Some(20), Some(3000)] {
        changes_capitals(drive, typed);
    }
}

#[test]
fn where_both_names_are_one_file() {
    [Settings::apfs, Settings::ntfs, Settings::exfat].into_iter().for_each(on);
}

#[test]
#[ignore = "two pages, or a kept copy, until S50 is built"]
fn where_the_drive_tells_them_apart() {
    on(Settings::ext4);
}
