//! What the history costs, measured on the real drive.

use crate::machine::Machine;
use crate::{Entry, Errand, FilePath, Message, Sizes, Store};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// `cargo test --release -p store --lib what_the_history_costs -- --ignored --nocapture`, on a quiet computer.
#[test]
#[ignore = "a measurement"]
fn what_the_history_costs() {
    let folder = std::env::temp_dir().join(format!("tine-costs-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("graph/pages")).unwrap();
    let text = "- a line of some forty letters, as they are\n";
    for n in 0..10_000 {
        std::fs::write(folder.join(format!("graph/pages/{n}.md")), text.repeat(20 + n % 100)).unwrap();
    }
    let drawers = folder.join("drawers");
    let sizes = Sizes { young: Duration::ZERO, ..Sizes::USUAL };
    let open = || {
        let (sender, news) = channel::<Message>();
        let begin = Instant::now();
        let machine = Machine::default();
        let (store, _) =
            crate::open_in(machine, &folder.join("graph"), &drawers, false, sender, sizes).expect("it opens");
        (store, news, begin.elapsed())
    };
    let held = |text: &str| Some(text.as_bytes().into());
    let median = |mut all: Vec<Duration>| {
        all.sort();
        all[all.len() / 2]
    };
    // the next one can open it only then
    let close = |store: Store, news: Receiver<Message>| {
        store.close();
        news.iter().find(|m| *m == Message::Closed).unwrap();
    };
    let a_start = || {
        let (store, news, took) = open();
        close(store, news);
        took
    };
    let starts = || median((0..9).map(|_| a_start()).collect());
    let history = |store: &Store, news: &Receiver<Message>| {
        let begin = Instant::now();
        let ticket = store.history(None);
        let is_it = |m| if let Message::History(t, h) = m { (t == ticket).then_some(h) } else { None };
        (news.iter().find_map(is_it).unwrap().unwrap(), begin.elapsed())
    };
    a_start();
    println!("a start, no history: {:?}", starts());

    // A day: thirty pages, each saved a hundred times with a line more.
    let (store, news, _) = open();
    let mut typed = 0;
    let begin = Instant::now();
    for round in 0..100 {
        let one = |n: usize| {
            let path = FilePath::new(&format!("pages/{n}.md")).unwrap();
            let old = text.repeat(20 + n % 100 + round);
            typed += old.len() + text.len();
            Errand { path, from: held(&old), to: held(&(old.clone() + text)) }
        };
        let all: Vec<Errand> = (0..30).map(one).collect();
        let number = |errand| store.log(Entry { errands: vec![errand], ..Entry::default() }).errands[0];
        let mut left: Vec<_> = all.into_iter().map(number).collect();
        while !left.is_empty() {
            if let Message::Finished(_, number, _) = news.recv().unwrap() {
                left.retain(|n| *n != number);
            }
        }
    }
    println!("a hundred times thirty saves: {:?}", begin.elapsed());
    close(store, news);
    let (store, news, _) = open();
    std::thread::sleep(Duration::from_secs(1));
    let begin = Instant::now();
    let day = loop {
        let (now, _) = history(&store, &news);
        if now.waiting == 0 {
            break now;
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    println!("a day of 3,000 saves, {typed} bytes of text: {day:?}, in the history after {:?}", begin.elapsed());
    close(store, news);

    // A page of a megabyte is written three hundred times, each time all of it another text.
    let (store, news, _) = open();
    let save = |name: &str, from: &str, to: &str| {
        let errand = Errand { path: FilePath::new(name).unwrap(), from: held(from), to: held(to) };
        let number = store.log(Entry { errands: vec![errand], ..Entry::default() }).errands[0];
        news.iter().find(|m| matches!(m, Message::Finished(_, n, _) if *n == number)).unwrap();
    };
    let small = |n: usize, version: usize| format!("- version {version} of small page {n}\n");
    for n in 0..20 {
        let name = format!("pages/{}.md", 100 + n);
        save(&name, &text.repeat(20 + n), &small(n, 1));
        save(&name, &small(n, 1), &small(n, 2));
    }
    let big = |n: usize| {
        (0..32_768).map(|i| format!("- {:028x}\n", (i * 7919 + n) as u128 * 0x9e37_79b9_7f4a_7c15)).collect::<String>()
    };
    let mut before = text.repeat(20);
    let begin = Instant::now();
    let mut longest = Duration::ZERO;
    for n in 0..300 {
        let new = big(n);
        let begin = Instant::now();
        save("pages/200.md", &before, &new);
        longest = longest.max(begin.elapsed());
        before = new;
    }
    println!("300 megabytes written in {:?}, the slowest save {longest:?}, with its pause", begin.elapsed());
    close(store, news);
    let (store, news, _) = open();
    while history(&store, &news).0.waiting > 0 {
        std::thread::sleep(Duration::from_secs(1));
    }
    println!("then: {:?}", history(&store, &news));
    let drawer = std::fs::read_dir(&drawers).unwrap().map(|e| e.unwrap().path()).find(|p| p.is_dir()).unwrap();
    let files = std::fs::read_dir(drawer.join("history")).unwrap().map(|e| e.unwrap().path().display().to_string());
    let said = crate::texts_in(&files.collect::<Vec<_>>(), |path| std::fs::read(path).ok());
    let said = String::from_utf8(said).unwrap();
    for n in 0..20 {
        assert!(said.contains(&small(n, 1)) && said.contains(&small(n, 2)), "small page {n} has lost a version");
    }
    close(store, news);

    let drawer = std::fs::read_dir(&drawers).unwrap().map(|e| e.unwrap().path()).find(|p| p.is_dir()).unwrap();
    for n in 0..50_000u128 {
        let name = format!("{:032x}-1-{}-{}-1.texts", n / 5, 1_700_000_000_000 + n, 1_700_000_000_000 + n);
        std::fs::write(drawer.join("history").join(name), text.repeat(80)).unwrap();
    }
    println!("a start, 50,000 files in the history: {:?}", starts());
    let (store, news, _) = open();
    println!("how far it goes: {:?}", history(&store, &news));
    let begin = Instant::now();
    while history(&store, &news).0.waiting > 0 {
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("and after what was too much has gone: {:?}, {:?}", history(&store, &news), begin.elapsed());
    close(store, news);
    std::fs::remove_dir_all(&folder).unwrap();
}
