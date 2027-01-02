//! A drive that takes a second for each flush: nothing waits for more of them than safety needs (14, M5a), and nobody
//! forgets to wake the next.
use authority::{RenamePage, What, Who};
use sim_world::*;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const PAGE: &str = "/graph/pages/a.md";
const FLUSH: Duration = Duration::from_secs(1);

fn is_slow(env: &Env) {
    for volume in ["/graph", "/home"] {
        env.set(volume, |s| s.flush_takes = FLUSH);
    }
}

/// Also in other orders of the threads.
fn try_all(life: impl Fn(&Env) + Clone + 'static) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.mount("/home", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        let life = life.clone();
        sim.limits.steps = 100_000;
        sim.program("tine", move |env| life(env));
        sim.run()
    };
    if let Some(failure) = every(&run, 1, 300).failure {
        panic!("{failure}");
    }
}

/// A first opening writes two small files whole; all else is flushed while the pages are being read. What is written
/// meanwhile gets into its file.
#[test]
fn opening_does_not_wait_for_the_drive() {
    try_all(|env| {
        is_slow(env);
        for (most, word) in [(2 * FLUSH, "ours"), (FLUSH, "more")] {
            let begun = env.elapsed();
            let mut tine = Tine::open(env).unwrap();
            let opened = env.elapsed() - begun;
            tine.until(|t| t.page().is_some());
            let read = env.elapsed() - begun;
            tine.asks_for(word);
            tine.until(move |t| t.env.text(PAGE).is_some_and(|text| text.contains(word)));
            closes(&mut tine);
            drop(tine);
            // Judged only now: a program that panics while it opens would leave its threads hanging.
            assert!(
                opened <= most + FLUSH / 4 && read <= most + FLUSH / 2,
                "opened after {opened:?}, read after {read:?}"
            );
            env.sleep(Duration::from_secs(10));
        }
    });
}

/// Three flushes: of the log, of the text beside its file, and of its name there. The pause after typing runs beside the
/// first of them.
#[test]
fn a_word_is_in_its_file_after_three_flushes() {
    try_all(|env| {
        let mut tine = Tine::open(env).unwrap();
        tine.until(|t| t.page().is_some());
        passes(&mut tine, Duration::from_secs(5));
        is_slow(env);
        let begun = env.elapsed();
        let word = types(&tine, "a", " ours");
        tine.asks_as(Who::Me, word);
        tine.until(|t| t.env.text(PAGE).as_deref() == Some("- start ours\n"));
        // At most 0.3 s before the log is written (D2).
        let took = env.elapsed() - begun;
        assert!(took <= 3 * FLUSH + Duration::from_millis(450), "in its file after {took:?}");
    });
}

/// He goes on a moment after the first word, as in the next cell of a table: what is owed for the file by then waits for
/// that, and doesn't go first with the text before. So it is one flush more: that of the log which was under way.
#[test]
fn what_follows_at_once_is_not_behind_a_save_of_the_text_before() {
    for after in [200, 400, 700] {
        try_all(move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            passes(&mut tine, Duration::from_secs(5));
            is_slow(env);
            let mut row = Row::of(&mut tine);
            let word = types(&tine, "a", " ours");
            row.wishes(&mut tine, word);
            passes(&mut tine, Duration::from_millis(after));
            let begun = env.elapsed();
            let word = types(&tine, "a", " too");
            row.wishes(&mut tine, word);
            tine.until(|t| t.env.text(PAGE).as_deref() == Some("- start ours too\n"));
            let took = env.elapsed() - begun;
            closes(&mut tine);
            assert!(took <= 4 * FLUSH + Duration::from_millis(450), "{after} ms later: in its file after {took:?}");
        });
    }
}

/// What was typed and taken back leaves nothing to come: the word before it does not wait any longer for that.
#[test]
fn what_was_taken_back_holds_up_nothing() {
    try_all(|env| {
        let mut tine = Tine::open(env).unwrap();
        tine.until(|t| t.page().is_some());
        passes(&mut tine, Duration::from_secs(5));
        let begun = env.elapsed();
        let mut row = Row::of(&mut tine);
        let word = types(&tine, "a", " ours");
        row.wishes(&mut tine, word);
        passes(&mut tine, Duration::from_millis(400));
        let word = types(&tine, "a", " too");
        row.wishes(&mut tine, word);
        row.wishes(&mut tine, undo());
        tine.until(|t| t.env.text(PAGE).as_deref() == Some("- start ours\n"));
        let took = env.elapsed() - begun;
        closes(&mut tine);
        assert!(took <= Duration::from_millis(1500), "in its file after {took:?}");
    });
}

/// The page gets another name, and so another file, while what was typed is on its way to the log. The save of what the
/// old file is to hold still waits for nothing: what comes next there is its deletion, which is no part of it.
#[test]
fn a_page_renamed_on_the_way_to_the_log_is_soon_in_its_new_file() {
    for after in [100, 400, 700] {
        try_all(move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            passes(&mut tine, Duration::from_secs(5));
            is_slow(env);
            let mut row = Row::of(&mut tine);
            for (word, pause) in [(" ours", after), (" too", 50)] {
                let word = types(&tine, "a", word);
                row.wishes(&mut tine, word);
                passes(&mut tine, Duration::from_millis(pause));
            }
            let begun = env.elapsed();
            let page = page(&tine, "a").id;
            let (name, into) = ("z".to_owned(), vec![]);
            let what = RenamePage { page, name, is_sure: false, into, takes_alias: false, had: None };
            row.wishes(&mut tine, What::RenamePage(what));
            let new = "/graph/pages/z.md";
            tine.until(|t| t.env.text(new).as_deref() == Some("- start ours too\n") && t.env.text(PAGE).is_none());
            let took = env.elapsed() - begun;
            closes(&mut tine);
            assert_eq!(env.text(new).as_deref(), Some("- start ours too\n"));
            assert_eq!(env.text(PAGE), None);
            assert!(took <= 14 * FLUSH + Duration::from_millis(450), "{after} ms later: in its file after {took:?}");
        });
    }
}

/// Letters on three pages, written by another program a moment before, all within the time after which the log is written.
fn types_on_three(env: &Env) -> Tine {
    let mut tine = Tine::open(env).unwrap();
    tine.until(|t| t.page().is_some());
    passes(&mut tine, Duration::from_secs(5));
    let mut row = Row::of(&mut tine);
    for page in ["a", "b", "c"] {
        let what = types(&tine, page, " ours");
        row.wishes(&mut tine, what);
    }
    tine
}

fn three_pages(life: impl Fn(&Env) + Clone + 'static) {
    try_all(move |env| {
        for page in ["b", "c"] {
            env.put(&format!("/graph/pages/{page}.md"), "- start\n");
        }
        life(env);
    });
}

/// That they were typed at the same time makes them no act over several files: nothing is flushed before the log.
#[test]
fn letters_on_several_pages_are_safe_after_one_flush() {
    three_pages(|env| {
        let slow = env.clone();
        env.sleep(Duration::from_secs(1));
        let mut tine = types_on_three(env);
        is_slow(&slow);
        let begun = env.elapsed();
        passes(&mut tine, Duration::from_millis(100)); // they have been taken
        assert!(!tine.authority.at_the_end().is_logged);
        tine.until(|t| t.authority.at_the_end().is_logged);
        let took = env.elapsed() - begun;
        closes(&mut tine);
        assert!(took <= FLUSH + Duration::from_millis(400), "in the log after {took:?}");
    });
}

/// Nor does one wait for the other's file.
#[test]
fn a_page_that_cannot_be_written_keeps_no_other_from_its_file() {
    three_pages(|env| {
        env.set_allowed(PAGE, true, false).unwrap();
        let mut tine = types_on_three(env);
        passes(&mut tine, Duration::from_secs(20));
        let texts = ["a", "b", "c"].map(|page| env.text(&format!("/graph/pages/{page}.md")).unwrap());
        env.set_allowed(PAGE, true, true).unwrap();
        closes(&mut tine);
        assert_eq!(texts, ["- start\n", "- start ours\n", "- start ours\n"]);
    });
}
