//! Another program has deleted the file of a page: its text is in the list of kept texts, and the page is an empty one like
//! any other: whoever writes there begins it anew, and what is kept can go back (T14, chapter 12).
use authority::{DeletePage, Message, News, OfCore, PutBack, What};
use page::print_of_page;
use sim_world::{Clock, Files, Settings, Sim, every};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const A: &str = "/graph/pages/a.md";
const SECOND: Duration = Duration::from_secs(1);

fn does(tine: &mut Tine, row: &mut Row, what: What) -> Vec<String> {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish)
}

fn shows(tine: &mut Tine, row: &Row) {
    let pages = vec![page(tine, "a").id];
    tine.takes(Message::Listen { sender: row.me, pages });
}

/// The file is gone, and Tine believes it.
fn is_deleted_elsewhere(tine: &mut Tine) {
    tine.env.remove(A.as_ref()).unwrap();
    passes(tine, 15 * SECOND);
}

fn kept(tine: &mut Tine, row: &Row) -> Vec<(authority::KeptId, String)> {
    let before = tine.heard.len();
    tine.takes(Message::KeptTexts { sender: row.me });
    let last = |t: &Tine| {
        t.heard[before..].iter().rev().find_map(|(_, news)| match news {
            News::Kept(texts) => Some(texts.iter().map(|t| (t.id, t.text.clone())).collect()),
            _ => None,
        })
    };
    tine.until(|t| last(t).is_some());
    last(tine).unwrap()
}

fn told(tine: &Tine, row: &Row) -> Vec<String> {
    let mine = tine.heard.iter().filter(|(to, _)| *to == row.me);
    let told = mine.filter_map(|(_, news)| match news {
        News::Accepted(accepted) => Some(accepted.told.iter().map(|t| format!("{t:?}"))),
        _ => None,
    });
    told.flatten().collect()
}

#[test]
fn one_can_write_there_again() {
    lives(|tine| {
        let mut row = Row::of(tine);
        shows(tine, &row);
        let typed = types(tine, "a", " now");
        does(tine, &mut row, typed);
        passes(tine, 5 * SECOND);
        is_deleted_elsewhere(tine);
        assert_eq!((text(tine, "a"), tine.env.text(A)), (String::new(), None), "nobody makes the file again");
        assert_eq!(told(tine, &row), [format!("DeletedElsewhere {{ page: {:?} }}", page(tine, "a").id)]);
        let typed = types(tine, "a", "anew");
        assert_eq!(does(tine, &mut row, typed), ["done"]);
        tine.until(|t| t.env.text(A).is_some_and(|text| text.contains("anew")));
        let there = kept(tine, &row);
        assert_eq!(there.iter().map(|k| &*k.1).collect::<Vec<_>>(), ["- one\n- two now\n"]);
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::PutBack(PutBack { text: there[0].0 }))), ["done"]);
        passes(tine, 5 * SECOND);
        assert!(tine.env.text(A).unwrap().ends_with(
            "- one
- two now
"
        ));
        assert_eq!(kept(tine, &row), []);
        closes(tine);
    });
}

#[test]
fn what_is_kept_goes_back_to_the_empty_page() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_deleted_elsewhere(tine);
        let there = kept(tine, &row);
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::PutBack(PutBack { text: there[0].0 }))), ["done"]);
        tine.until(|t| t.env.text(A).is_some_and(|text| text == "- one\n- two\n"));
        // and once more, as it is a page like any other; also deleted here
        is_deleted_elsewhere(tine);
        let there = kept(tine, &row);
        assert_eq!(there.len(), 1);
        does(tine, &mut row, What::OfCore(OfCore::PutBack(PutBack { text: there[0].0 })));
        let page = page(tine, "a");
        let deletes = DeletePage { page: page.id, print: print_of_page(&page), called: None };
        assert_eq!(does(tine, &mut row, What::DeletePage(deletes)), ["done"]);
        passes(tine, 5 * SECOND);
        assert_eq!((tine.env.text(A), text(tine, "a")), (None, String::new()));
        closes(tine);
    });
}

/// Before the start somebody has written an old copy over the file, or changed the same words: whoever shows the page first
/// hears what has become of it (D6, D8).
#[test]
fn what_was_joined_at_the_start_is_told() {
    for (mine, his, expected) in [
        (" now", Some("- one\n"), "PutBack"),
        ("x", Some("- one\n- twoy\n"), "TwoWordings"),
        ("x", None, "DeletedElsewhere"),
    ] {
        let run = move |sim: &mut Sim| {
            let env = sim.env();
            env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
            env.put(A, "- one\n- two\n");
            sim.program("tine", move |env| {
                let mut tine = Tine::open(env).unwrap();
                tine.until(|t| t.page().is_some());
                let mut row = Row::of(&mut tine);
                let typed = types(&tine, "a", mine);
                does(&mut tine, &mut row, typed);
                passes(&mut tine, 5 * SECOND);
                closes(&mut tine);
                drop(tine);
                env.sleep(SECOND);
                match his {
                    Some(his) => env.put(A, his),
                    None => env.remove(std::path::Path::new(A)).unwrap(),
                }
                let mut tine = Tine::open(env).unwrap();
                passes(&mut tine, 3 * SECOND);
                let row = Row::of(&mut tine);
                tine.takes(Message::PageOf { sender: row.me, name: "a".into() });
                passes(&mut tine, SECOND);
                shows(&mut tine, &row);
                let told = told(&tine, &row);
                assert!(told.iter().any(|t| t.contains(expected)), "{expected}: {told:?}, {:?}", text(&tine, "a"));
                closes(&mut tine);
            });
            sim.run()
        };
        if let Some(failure) = every(&run, 0, 1).failure {
            panic!("{failure}");
        }
    }
}

/// The other program brings the file back, as it was or with more, before or after somebody has written here.
#[test]
fn the_file_comes_again() {
    for (typed, his) in [(None, "- one\n- two\n"), (None, "- one\n- two\n- his\n"), (Some("anew"), "- one\n- two\n")] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            is_deleted_elsewhere(tine);
            if let Some(typed) = typed {
                let typed = types(tine, "a", typed);
                does(tine, &mut row, typed);
                passes(tine, 5 * SECOND);
            }
            tine.env.put(A, his);
            passes(tine, 20 * SECOND);
            let (page, file) = (text(tine, "a"), tine.env.text(A).unwrap());
            assert_eq!(page, file);
            assert!(his.lines().all(|line| page.contains(line)), "{page}");
            let kept = kept(tine, &row);
            assert!(typed.is_none_or(|t| page.contains(t) || kept.iter().any(|k| k.1.contains(t))), "{page}: {kept:?}");
            closes(tine);
        });
    }
}

/// The file goes, he types on, and Tine is closed before it believes that the file is gone: his words are among the kept
/// texts at the next start. The last one has waited until it was known.
#[test]
fn closed_before_it_is_believed() {
    for (before, after) in [(0, 0), (0, 2000), (500, 100), (1500, 2000), (3500, 0), (3500, 2000), (6000, 2000)] {
        let run = move |sim: &mut Sim| {
            let env = sim.env();
            env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
            env.put(A, "- one\n- two\n");
            sim.program("tine", move |env| {
                let mut tine = Tine::open(env).unwrap();
                tine.until(|t| t.page().is_some());
                let mut row = Row::of(&mut tine);
                shows(&mut tine, &row);
                passes(&mut tine, 20 * SECOND);
                env.remove(std::path::Path::new(A)).unwrap();
                passes(&mut tine, Duration::from_millis(before));
                let typed = types(&tine, "a", " typed");
                let wish = row.wishes(&mut tine, typed);
                row.until_done(&mut tine, wish);
                passes(&mut tine, Duration::from_millis(after));
                closes(&mut tine);
                drop(tine);
                env.sleep(SECOND);
                let mut tine = Tine::open(env).unwrap();
                let row = Row::of(&mut tine);
                tine.takes(Message::PageOf { sender: row.me, name: "a".into() });
                passes(&mut tine, SECOND);
                shows(&mut tine, &row);
                passes(&mut tine, 15 * SECOND);
                let kept = kept(&mut tine, &row);
                if before < 5000 {
                    assert_eq!(env.text(A), None);
                    assert!(
                        matches!(&*kept, [(_, one)] if one == "- one\n- two typed\n"),
                        "{before} {after}: {kept:?}"
                    );
                } else {
                    assert!(env.text(A).is_some_and(|text| text.contains("typed")), "he has begun it anew");
                }
                closes(&mut tine);
            });
            sim.run()
        };
        if let Some(failure) = every(&run, 0, 1).failure {
            panic!("{failure}");
        }
    }
}
