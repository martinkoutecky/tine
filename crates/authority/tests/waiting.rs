//! Acts over several files that have to wait (T4, T17), and deleting a page (D10), over the real store in the simulated
//! world.
use authority::{
    Answers, Attach, Attached, Clip, Cursor, Cut, Delete, DeletePage, Expects, Given, MayChange, Message, Move, News,
    OfCore, Paste, PasteAt, Place, Seen, Spot, Told, UndoWhich, What, Who, Wish,
};
use page::print_of_page;
use sim_world::*;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const A: &str = "/graph/pages/a.md";
const B: &str = "/graph/pages/b.md";
const SECOND: Duration = Duration::from_secs(1);

fn deletes(tine: &Tine, name: &str) -> What {
    let page = page(tine, name);
    What::DeletePage(DeletePage { page: page.id, print: print_of_page(&page), called: None })
}
/// The first block of `a` to the end of `b`.
fn moves(tine: &Tine) -> What {
    let (a, b) = (page(tine, "a"), page(tine, "b"));
    let to = Place { page: b.id, under: None, after: b.blocks().last().map(|b| b.id) };
    What::Move(Move { page: a.id, blocks: vec![a.blocks().next().unwrap().id], to })
}
/// What was typed a moment ago comes to the trash too, and Undo and Redo go there and back.
#[test]
fn a_page_is_deleted_and_comes_back() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let typed = types(tine, "a", " now");
        row.wishes(tine, typed);
        let deletes = deletes(tine, "a");
        let wish = row.wishes(tine, deletes);
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish), ["done"]);
        let empty = page(tine, "a");
        assert_eq!((empty.head().text(), empty.blocks().count(), &empty.file), ("", 0, &None));
        tine.until(|t| t.env.text(A).is_none());
        assert_eq!(trash(&tine.env), ["- one\n- two now\n"]);

        let wish = row.wishes(tine, undo());
        row.until_done(tine, wish);
        tine.until(|t| t.env.text(A).is_some_and(|text| text == "- one\n- two now\n"));
        let wish = row.wishes(tine, What::OfCore(OfCore::Redo(UndoWhich::default())));
        row.until_done(tine, wish);
        tine.until(|t| t.env.text(A).is_none());
        // whoever types there begins it anew
        let typed = types(tine, "a", "anew");
        row.wishes(tine, typed);
        tine.until(|t| t.env.text(A).is_some_and(|text| text == "anew\n" || text == "- anew\n"));
        assert_eq!(trash(&tine.env).len(), 2);
        assert_eq!(tine.env.text(B).unwrap(), "- three\n");
        closes(tine);
    });
}

/// Another program makes the file again: it is what it says, whoever had deleted it.
#[test]
fn a_deleted_page_that_comes_from_elsewhere() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let deletes = deletes(tine, "a");
        row.wishes(tine, deletes);
        tine.until(|t| t.env.text(A).is_none());
        tine.env.put(A, "- one\n- two\n- his\n");
        tine.until(|t| text(t, "a") == "- one\n- two\n- his\n");
        passes(tine, 20 * SECOND);
        assert_eq!(tine.env.text(A).unwrap(), "- one\n- two\n- his\n");
        closes(tine);
    });
}

/// D3, 19: the file could not be moved yet when another program wrote into it. It goes to the trash as he has left it, what
/// is new in it stands on the page, and what he had overwritten is among the kept texts.
#[test]
fn another_program_writes_into_a_file_that_is_still_to_go() {
    for (his, page_after) in [("- one\n- 2\n- his\n", "- 2\n- his\n"), ("- one\n", "")] {
        lives(move |tine| {
            tine.env.set_allowed("/graph/pages", true, false).unwrap();
            let mut row = Row::of(tine);
            let deletes = deletes(tine, "a");
            let wish = row.wishes(tine, deletes);
            row.until_done(tine, wish);
            passes(tine, 5 * SECOND);
            tine.env.put(A, his);
            passes(tine, 10 * SECOND);
            assert_eq!(tine.env.text(A).unwrap(), his);
            tine.env.set_allowed("/graph/pages", true, true).unwrap();
            passes(tine, 40 * SECOND);
            assert_eq!(text(tine, "a"), page_after);
            assert_eq!(tine.env.text(A).unwrap_or_default(), page_after);
            assert_eq!(trash(&tine.env), [his]);
            assert_eq!(tine.authority.standing().kept_texts, 1);
            closes(tine);
        });
    }
}

/// D3: the page has a block again, which goes into a new file, when he writes into the old one, in the half second before that
/// is taken away. Both errands are carried out all the same, and the new file is ours.
#[test]
fn another_program_writes_into_a_file_that_is_to_go_and_come_anew() {
    let his = "- one\n- two\n- his\n";
    let after = |pause: u64| {
        lives(move |tine| {
            let mut row = Row::of(tine);
            let deletes = deletes(tine, "a");
            let wish = row.wishes(tine, deletes);
            row.until_done(tine, wish);
            let (a, b) = (page(tine, "a").id, page(tine, "b"));
            let blocks = b.blocks().map(|b| b.id).collect();
            let to = Place { page: a, under: None, after: None };
            let wish = row.wishes(tine, What::Move(Move { page: b.id, blocks, to }));
            row.until_done(tine, wish);
            passes(tine, Duration::from_millis(pause));
            if tine.env.text(A).is_none_or(|text| text.contains("three")) {
                return closes(tine); // too late
            }
            tine.env.put(A, his);
            passes(tine, 40 * SECOND);
            assert_eq!(trash(&tine.env), [his]);
            assert_eq!(text(tine, "a"), "- three\n- his\n");
            assert_eq!(tine.env.text(A).unwrap(), "- three\n- his\n");
            closes(tine);
        });
    };
    (0..10).map(|n| n * 100).for_each(after);
}

/// Another program has the file open, and on Windows nobody else can move it then.
fn holds_a(env: &Env) {
    holds_a_for(env, HELD);
}
fn holds_a_for(env: &Env, seconds: u64) {
    env.sleep(5 * SECOND);
    let _ = actors::scanner(env, Path::new(A), Duration::from_secs(seconds));
}
const HELD: u64 = 100;

/// D10: after a minute every window names it, and the user may have the page back; then it never happens later.
#[test]
fn a_file_that_cannot_be_deleted() {
    lives(|tine| {
        tine.env.set_allowed("/graph/pages", true, false).unwrap();
        let (mut row, other) = (Row::of(tine), Row::of(tine));
        let deletes = deletes(tine, "a");
        let wish = row.wishes(tine, deletes);
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish), ["done"]);
        passes(tine, Duration::from_secs(2 * HELD));
        let a = page(tine, "a");
        assert!(a.file.is_none(), "nobody has asked for it");
        for me in [row.me, other.me] {
            let named = |(to, n): &(_, News)| *to == me && matches!(n, News::Unsaved(all) if all[0].may_come_back);
            assert!(tine.heard.iter().any(named), "also one that has wished for nothing");
        }
        tine.takes(Message::Undelete { page: a.id });
        tine.until(|t| page(t, "a").file.is_some());
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        let told = tine
            .heard
            .iter()
            .filter(|(_, n)| matches!(n, News::Accepted(a) if matches!(a.told[..], [Told::NotDeleted { .. }])));
        assert!(told.map(|(to, _)| *to).eq([row.me, other.me]), "also one that has wished for nothing");
        tine.env.set_allowed("/graph/pages", true, true).unwrap();
        passes(tine, Duration::from_secs(2 * HELD));
        assert_eq!(tine.env.text(A).unwrap(), "- one\n- two\n");
        assert_eq!(trash(&tine.env), [""; 0]);
        // that step is gone
        let wish = row.wishes(tine, undo());
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish), ["NothingToUndo"]);
        closes(tine);
    });
}

/// The drive has not answered the last try yet when that deletion is to be struck out. What is typed on another page is safe
/// all the same; what is typed there waits for the answer.
#[test]
fn a_file_that_cannot_be_deleted_on_a_drive_that_hangs() {
    lives(|tine| {
        tine.env.set_allowed("/graph/pages", true, false).unwrap();
        let mut row = Row::of(tine);
        let deletes = deletes(tine, "a");
        let wish = row.wishes(tine, deletes);
        row.until_done(tine, wish);
        passes(tine, 50 * SECOND);
        tine.env.hangs(A, 200 * SECOND);
        let typed = types(tine, "b", " beside");
        row.wishes(tine, typed);
        passes(tine, 30 * SECOND);
        let a = page(tine, "a").id;
        tine.takes(Message::Undelete { page: a });
        let typed = types(tine, "b", " and more");
        let wish = row.wishes(tine, typed);
        passes(tine, 5 * SECOND);
        assert_eq!(row.answers(tine, wish), ["done"]);
        let log = tine
            .env
            .files("/home/drawers")
            .iter()
            .filter_map(|f| tine.env.bytes(f))
            .any(|bytes| String::from_utf8_lossy(&bytes).contains(" and more"));
        assert!(log, "it is in the log");
        let typed = types(tine, "a", "anew");
        let wish = row.wishes(tine, typed);
        tine.env.set_allowed("/graph/pages", true, true).unwrap();
        tine.until(|t| row.is_done(t, wish));
        passes(tine, 300 * SECOND);
        assert!(text(tine, "a").contains("anew"));
        for path in [A, B] {
            let name = if path == A { "a" } else { "b" };
            assert_eq!(tine.env.text(path).unwrap(), text(tine, name));
        }
        closes(tine);
    });
}

/// The same if it was deleted before the start, and a letter was typed there, taken back, and the page deleted again since:
/// its text is only in the file.
#[test]
fn a_file_that_cannot_be_deleted_from_before_the_start() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        sim.limits.steps = 40_000;
        sim.program("before", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            env.set_allowed("/graph/pages", true, false).unwrap();
            let mut row = Row::of(&mut tine);
            let deletes = deletes(&tine, "a");
            row.wishes(&mut tine, deletes);
            passes(&mut tine, 5 * SECOND);
        });
        sim.program("after", |env| {
            env.sleep(10 * SECOND);
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            assert!(page(&tine, "a").file.is_none());
            let mut row = Row::of(&mut tine);
            let typed = types(&tine, "a", "anew");
            row.wishes(&mut tine, typed);
            row.wishes(&mut tine, undo());
            let deletes = deletes(&tine, "a");
            let wish = row.wishes(&mut tine, deletes);
            row.until_done(&mut tine, wish);
            assert!(page(&tine, "a").file.is_none());
            passes(&mut tine, 100 * SECOND);
            let page = page(&tine, "a").id;
            tine.takes(Message::Undelete { page });
            passes(&mut tine, SECOND);
            assert_eq!(text(&tine, "a"), "- one\n- two\n");
            assert_eq!(env.text(A).unwrap(), "- one\n- two\n");
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// What another program wrote while Tine was closed comes before what was typed upon it, also at the next start; so his next
/// text, begun from his own, takes nothing of ours away.
#[test]
fn typed_upon_a_change_of_before_the_start_and_never_written() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        sim.limits.steps = 40_000;
        sim.program("first", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let mut row = Row::of(&mut tine);
            let typed = types(&tine, "a", " typed");
            row.wishes(&mut tine, typed);
            passes(&mut tine, 5 * SECOND);
            closes(&mut tine);
            assert_eq!(env.text(A).unwrap(), "- one\n- two typed\n");
        });
        sim.program("second", |env| {
            env.sleep(20 * SECOND);
            env.put(A, "- one\n- two typed\n- his\n");
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            env.set_allowed("/graph/pages", true, false).unwrap();
            let mut row = Row::of(&mut tine);
            let typed = types(&tine, "a", " again");
            row.wishes(&mut tine, typed);
            passes(&mut tine, 5 * SECOND);
            assert_eq!(env.text(A).unwrap(), "- one\n- two typed\n- his\n");
        });
        sim.program("third", |env| {
            env.sleep(40 * SECOND);
            env.set_allowed("/graph/pages", true, true).unwrap();
            env.put(A, "- one\n- two typed\n- his\n- more\n");
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            passes(&mut tine, 5 * SECOND);
            assert_eq!(env.text(A).unwrap(), "- one\n- two typed\n- his again\n- more\n");
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Of one that can't even be read nobody knows whether it is still there: it is tried on, and nothing waits for it.
#[test]
fn a_file_that_cannot_be_deleted_and_not_read() {
    lives_beside(
        |env| holds_a_for(env, 80),
        |tine| {
            passes(tine, 10 * SECOND);
            let mut row = Row::of(tine);
            let deletes = deletes(tine, "a");
            let wish = row.wishes(tine, deletes);
            row.until_done(tine, wish);
            passes(tine, 65 * SECOND);
            let typed = types(tine, "b", "beside");
            row.wishes(tine, typed);
            passes(tine, 3 * SECOND);
            assert!(tine.env.text(B).unwrap().contains("beside"));
            tine.until(|t| t.env.text(A).is_none());
            assert_eq!(trash(&tine.env), ["- one\n- two\n"]);
            assert!(page(tine, "a").file.is_none());
            closes(tine);
        },
    );
}

/// But if something was written there since, it is tried on.
#[test]
fn a_file_that_cannot_be_deleted_and_typing_there() {
    lives_beside(holds_a, |tine| {
        passes(tine, 10 * SECOND);
        let mut row = Row::of(tine);
        let deletes = deletes(tine, "a");
        let wish = row.wishes(tine, deletes);
        row.until_done(tine, wish);
        let typed = types(tine, "a", "anew");
        row.wishes(tine, typed);
        passes(tine, 100 * SECOND);
        assert!(text(tine, "a").contains("anew"));
        tine.until(|t| t.env.text(A).is_some_and(|text| text.contains("anew")));
        assert_eq!(trash(&tine.env), ["- one\n- two\n"]);
        closes(tine);
    });
}

/// The file is empty for a while: another program is writing it (D9).
fn is_being_written(tine: &mut Tine) {
    tine.env.put(B, "");
}

/// The file comes back word for word as it was: then nothing is taken in, and the act goes on all the same.
#[test]
fn an_act_waits_for_a_file_that_is_as_before() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_being_written(tine);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        passes(tine, 3 * SECOND);
        tine.env.put(B, "- three\n");
        passes(tine, 3 * SECOND);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "done");
        assert_eq!(text(tine, "b"), "- three\n- one\n");
        closes(tine);
    });
}

#[test]
fn an_act_waits_and_its_row_goes_on() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_being_written(tine);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        let typed = types(tine, "a", " on");
        let next = row.wishes(tine, typed);
        row.until_done(tine, next);
        let b = page(tine, "b").id;
        assert_eq!(row.answers(tine, wish), [format!("waits: Page({b:?})")]);
        assert_eq!(tine.authority.standing().waiting.len(), 1);
        assert_eq!(text(tine, "a"), "- one\n- two on\n");
        // asked once more, it still waits
        let again = tine.heard.len();
        let wish_again = Wish {
            what: undo(),
            given: Given {
                time: world::time(&tine.env).moment,
                stamps: row.stamps.take(1),
                cursor: Cursor::Stays,
                within: None,
                composition: None,
                pressed: None,
                links: vec![],
            },
            from: Who::Me,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        tine.takes(Message::Submit { sender: row.me, number: wish, wish: wish_again });
        assert!(matches!(tine.heard[again..], [(_, News::Waits(_))]));

        tine.env.put(B, "- three\n- four\n");
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "done");
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- two on\n".into(), "- three\n- one\n- four\n".into()));
        // what was asked for later goes back first
        let wish = row.wishes(tine, undo());
        row.until_done(tine, wish);
        assert_eq!(text(tine, "a"), "- two\n");
        let wish = row.wishes(tine, undo());
        row.until_done(tine, wish);
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- one\n- two\n".into(), "- three\n- four\n".into()));
        closes(tine);
    });
}

#[test]
fn an_undo_calls_it_off() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let typed = types(tine, "a", " old");
        row.wishes(tine, typed);
        is_being_written(tine);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        let typed = types(tine, "a", " new");
        let next = row.wishes(tine, typed);
        row.until_done(tine, next);
        for left in ["- one\n- two old\n", "- one\n- two old\n", "- one\n- two\n"] {
            let wish = row.wishes(tine, undo());
            row.until_done(tine, wish);
            assert_eq!((row.answers(tine, wish), text(tine, "a").as_str()), (vec!["done".to_owned()], left));
        }
        assert_eq!(row.answers(tine, wish).last().unwrap(), "CalledOff");
        passes(tine, 20 * SECOND);
        closes(tine);
    });
}

#[test]
fn closing_calls_it_off() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_being_written(tine);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        tine.until(|t| !row.answers(t, wish).is_empty());
        tine.env.put(B, "- three\n");
        closes(tine);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "CalledOff");
        assert_eq!(
            (tine.env.text(A).unwrap(), tine.env.text(B).unwrap()),
            ("- one\n- two\n".into(), "- three\n".into())
        );
    });
}

/// It can be read and not written; and it can't be read at all, for ten seconds.
#[test]
fn a_file_that_cannot_be_had() {
    lives(|tine| {
        let mut row = Row::of(tine);
        tine.env.set_allowed(B, true, false).unwrap();
        let b = page(tine, "b").id;
        let moves = moves(tine);
        let wish = row.wishes(tine, moves.clone());
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish), [format!("CannotWrite({b:?}, \"pages/b.md\")")]);
        tine.env.set_allowed(B, true, true).unwrap();
        tine.env.put(B, "- three\n- five\n");
        tine.env.set_allowed(B, false, false).unwrap();
        let (wish, began) = (row.wishes(tine, moves), tine.env.elapsed());
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish), [format!("waits: Page({b:?})"), format!("NoAnswer({b:?})")]);
        assert!(tine.env.elapsed() - began >= 10 * SECOND);
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        tine.env.set_allowed(B, true, true).unwrap();
        passes(tine, 20 * SECOND);
        closes(tine);
    });
}

/// D11: what is owed is saved, and then the backup is made, which has both files as they were before the act.
#[test]
fn a_backup_comes_first() {
    let written = lives(|tine| {
        tine.authority.backs_up_from(2);
        let mut row = Row::of(tine);
        let typed = types(tine, "a", " now");
        row.wishes(tine, typed);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "done");
        tine.until(|t| t.env.text(B).unwrap() == "- three\n- one\n");
        tine.until(|t| t.env.files("/home").iter().filter(|f| f.ends_with(".zip")).count() == 2);
        closes(tine);
    });
    let of_the_opening = written.iter().position(|f| f.ends_with(".zip")).unwrap();
    let after = written[of_the_opening + 1..].iter();
    let mut kinds: Vec<_> = after.filter(|f| f.ends_with(".zip") || **f == A || **f == B).collect();
    kinds.dedup();
    assert!(kinds.starts_with(&[&A.to_owned()]), "{kinds:?}");
    assert!(kinds.iter().any(|f| f.ends_with(".zip")) && kinds.iter().any(|f| *f == B), "{kinds:?}");
}

/// The act has gone on when the drive takes no more of the backup: it is done, and somebody says that there is none.
#[test]
fn a_backup_that_fails_behind_the_act_is_told() {
    lives(|tine| {
        tine.authority.backs_up_from(2);
        let is_zip = |t: &Tine| t.env.files("/home").into_iter().find(|f| f.ends_with(".zip"));
        tine.until(move |t| is_zip(t).is_some());
        let shelf = is_zip(tine).unwrap();
        tine.env.set_allowed(shelf.rsplit_once('/').unwrap().0, true, false).unwrap();
        let mut row = Row::of(tine);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "done");
        let is_told = |t: &Tine| t.heard.iter().any(|(_, news)| format!("{news:?}").contains("of_act: true"));
        tine.until(is_told);
        closes(tine);
    });
}

/// Whatever else was typed on both and waits: the page that gives a block is saved after the one that gets it.
#[test]
fn what_is_moved_is_in_its_new_file_before_it_leaves_the_old() {
    let files = [("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- three\n- a long one that goes\n")];
    let written = lives_with(
        &files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let typed = types(tine, "a", " and much more that is new");
            row.wishes(tine, typed);
            let b = page(tine, "b");
            let long = b.blocks().last().unwrap();
            let seen = Seen { block: long.id, print: page::print_of(long, page::Kind::Markdown) };
            row.wishes(tine, What::Delete(authority::Delete { page: b.id, blocks: vec![seen], unseen: false }));
            let moves = moves(tine);
            let wish = row.wishes(tine, moves);
            row.until_done(tine, wish);
            closes(tine);
            let texts = [A, B].map(|path| tine.env.text(path).unwrap());
            assert_eq!(texts, ["- two and much more that is new\n", "- three\n- one\n"]);
        },
    );
    let pages: Vec<_> = written.iter().filter(|f| **f == A || **f == B).collect();
    assert_eq!(pages, [B, A]);
}

/// The backup is made, but one of the pages that would change could not be read just then.
#[test]
fn not_without_that_page_in_the_backup() {
    let another = |env: &Env| {
        assert!(env.wait_for_text(A, "- one\n- two now\n", 10 * SECOND));
        env.set_allowed(A, false, true).unwrap();
        while env.files("/home").iter().filter(|f| f.ends_with(".zip")).count() < 2 {
            env.sleep(Duration::from_millis(10));
        }
        env.set_allowed(A, true, true).unwrap();
    };
    lives_beside(another, |tine| {
        tine.authority.backs_up_from(2);
        let mut row = Row::of(tine);
        let typed = types(tine, "a", " now");
        row.wishes(tine, typed);
        let moves = moves(tine);
        let wish = row.wishes(tine, moves);
        row.until_done(tine, wish);
        assert_eq!(row.answers(tine, wish).last().unwrap(), "NoBackup(\"pages/a.md\")");
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n- two now\n", "- three\n"));
        closes(tine);
    });
}

/// Killed wherever it may be, the act is done wholly or not at all after the next start.
fn whole_or_not_at_all(what: fn(&Tine) -> What, is_done: fn(&Env) -> bool, is_not: fn(&Env) -> bool) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        env.put(B, "- three\n");
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.authority.backs_up_from(2);
            tine.until(|t| !t.authority.snapshot().reading);
            if env.life() == 0 {
                let mut row = Row::of(&mut tine);
                let wish = what(&tine);
                let wish = row.wishes(&mut tine, wish);
                row.until_done(&mut tine, wish);
            }
            closes(&mut tine);
        });
        sim.limits = Limits { in_turn: true, kills: 1, power_losses: 1, steps: 20_000, ..NO_LIMITS };
        sim.run()?;
        match (is_done(&env), is_not(&env)) {
            (true, false) | (false, true) => Ok(()),
            _ => Err(format!("by half: {:?} {:?} {:?}", env.text(A), env.text(B), trash(&env))),
        }
    };
    let searched = every(&run, 1, 3000);
    println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}
const NO_LIMITS: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 20_000 };

#[test]
fn a_deletion_is_whole_or_not_at_all() {
    whole_or_not_at_all(
        |tine| deletes(tine, "a"),
        |env| env.text(A).is_none() && trash(env) == ["- one\n- two\n"],
        |env| env.text(A).as_deref() == Some("- one\n- two\n") && trash(env).is_empty(),
    );
}

#[test]
fn a_move_is_whole_or_not_at_all() {
    whole_or_not_at_all(
        moves,
        |env| (env.text(A).unwrap().as_str(), env.text(B).unwrap().as_str()) == ("- two\n", "- three\n- one\n"),
        |env| (env.text(A).unwrap().as_str(), env.text(B).unwrap().as_str()) == ("- one\n- two\n", "- three\n"),
    );
}

/// Letters that another window has typed and that are still on their way, are waited for (T3), also the first it has typed.
#[test]
fn an_undo_waits_for_the_first_wish_of_another_window() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        let typed = types(tine, "a", " mine");
        mine.wishes(tine, typed);
        let on_its_way = types(tine, "b", " his");
        tine.takes(Message::Given { sender: other.me });
        let undoes = mine.wishes(tine, undo());
        let request = other.request(tine);
        assert!(mine.answers(tine, undoes).is_empty());
        let number = other.wishes(tine, on_its_way);
        tine.takes(Message::LastNumber { sender: other.me, request, number });
        mine.until_done(tine, undoes);
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- one\n- two mine\n".into(), "- three\n".into()));
        closes(tine);
    });
}

/// Nobody waits for a window that was given nothing, nor for one that has said since that this is all.
#[test]
fn an_undo_asks_only_a_window_that_may_owe_something() {
    lives(|tine| {
        let (mut mine, other) = (Row::of(tine), Row::of(tine));
        let is_asked = |t: &Tine| t.heard.iter().filter(|(_, n)| matches!(n, News::YourLast { .. })).count();
        for (asked, is_given) in [(0, false), (1, true), (1, false)] {
            let typed = types(tine, "a", " mine");
            mine.wishes(tine, typed);
            if is_given {
                tine.takes(Message::Given { sender: other.me });
            }
            let undoes = mine.wishes(tine, undo());
            if is_given {
                let request = other.request(tine);
                tine.takes(Message::LastNumber { sender: other.me, request, number: 0 });
            }
            mine.until_done(tine, undoes);
            assert_eq!((is_asked(tine), mine.answers(tine, undoes)), (asked, vec!["done".to_owned()]));
        }
        closes(tine);
    });
}

/// T3, T17: the other window says nothing for long. He is told, his own row goes on, and the Undo still means what was typed
/// before it, whenever that comes: neither what he has typed since, nor what was typed there after the answer.
#[test]
fn an_undo_that_waits_means_what_was_before_it() {
    for (says_so, a, b) in
        [(true, "- one\n- two mine since\n", "- three\n"), (false, "- one\n- two since\n", "- three his\n")]
    {
        lives(move |tine| {
            let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
            let typed = types(tine, "a", " mine");
            mine.wishes(tine, typed);
            let on_its_way = types(tine, "b", " his");
            tine.takes(Message::Given { sender: other.me });
            let undoes = mine.wishes(tine, undo());
            let request = other.request(tine);
            passes(tine, 5 * SECOND);
            assert_eq!(mine.answers(tine, undoes), ["waits: Window"]);
            let since = types(tine, "a", " since");
            let since = mine.wishes(tine, since);
            mine.until_done(tine, since);
            assert!(!mine.is_done(tine, undoes));
            if says_so {
                let number = other.wishes(tine, on_its_way);
                tine.takes(Message::LastNumber { sender: other.me, request, number });
                mine.until_done(tine, undoes);
            } else {
                tine.takes(Message::Without { sender: mine.me });
                mine.until_done(tine, undoes);
                let number = other.wishes(tine, on_its_way);
                other.until_done(tine, number);
            }
            assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), (a, b));
            tine.takes(Message::Gone { sender: other.me });
            closes(tine);
        });
    }
}

/// An answer to an earlier request says nothing about what was typed after it.
#[test]
fn an_old_answer_is_none_to_a_new_request() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        tine.takes(Message::Given { sender: other.me });
        let first = mine.wishes(tine, undo());
        let old = other.request(tine);
        tine.takes(Message::Without { sender: mine.me }); // he can't say so before he was told
        passes(tine, SECOND);
        assert!(!mine.is_done(tine, first));
        tine.takes(Message::Without { sender: mine.me });
        mine.until_done(tine, first);
        let typed = types(tine, "a", " mine");
        mine.wishes(tine, typed);
        tine.takes(Message::Given { sender: other.me });
        let on_its_way = types(tine, "b", " his");
        let second = mine.wishes(tine, undo());
        tine.takes(Message::LastNumber { sender: other.me, request: old, number: 0 });
        passes(tine, SECOND);
        assert_eq!(mine.answers(tine, second), ["waits: Window"]);
        let number = other.wishes(tine, on_its_way);
        let request = other.request(tine);
        tine.takes(Message::LastNumber { sender: other.me, request, number });
        mine.until_done(tine, second);
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n- two mine\n", "- three\n"));
        closes(tine);
    });
}

/// Each would wait for the other: the one asked for first goes first.
#[test]
fn two_undos_at_once_do_not_wait_for_each_other() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        for (row, page) in [(&mut mine, "a"), (&mut other, "b")] {
            let typed = types(tine, page, " typed");
            row.wishes(tine, typed);
            tine.takes(Message::Given { sender: row.me });
        }
        let (first, second) = (mine.wishes(tine, undo()), other.wishes(tine, undo()));
        for (row, number) in [(&mine, first), (&other, second)] {
            let request = row.request(tine);
            tine.takes(Message::LastNumber { sender: row.me, request, number });
        }
        mine.until_done(tine, first);
        other.until_done(tine, second);
        assert_eq!(
            (mine.answers(tine, first), other.answers(tine, second)),
            (vec!["done".into()], vec!["done".into()])
        );
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n- two\n", "- three\n"));
        closes(tine);
    });
}

/// N8: what a command was told is not done never happens later.
#[test]
fn a_command_that_waits_no_longer() {
    lives(|tine| {
        let (window, me) = (Row::of(tine), tine.authority.connect_command().sender);
        tine.takes(Message::Given { sender: window.me });
        let what = types(tine, "a", " by a command");
        let mut row = Row { me, stamps: rules::Stamps::of(77), number: 0 };
        let wish = row.wish(tine, what);
        tine.takes(Message::AskFor { sender: me, ticket: 1, wish });
        passes(tine, SECOND);
        let request = window.request(tine);
        tine.takes(Message::CallOff(Answers::Ticket { sender: me, ticket: 1 }));
        tine.takes(Message::LastNumber { sender: window.me, request, number: 0 });
        passes(tine, SECOND);
        let refused = |n: &News| matches!(n, News::Refused(r) if r.reason == authority::Reason::CalledOff);
        assert!(tine.heard.iter().any(|(to, n)| *to == me && refused(n)));
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
    });
}

/// T12: the files can't be written when Tine ends. It ends all the same as soon as the log has what was typed, and not before.
#[test]
fn it_ends_when_the_log_has_all() {
    lives(|tine| {
        let mut mine = Row::of(tine);
        tine.env.set_allowed("/graph/pages", true, false).unwrap();
        let typed = types(tine, "a", " mine");
        mine.wishes(tine, typed);
        tine.takes(Message::Close { patience: 2 * SECOND });
        tine.until(|t| t.closed.is_some());
        let Some(authority::Closed::StillUnsaved(left)) = &tine.closed else { panic!("{:?}", tine.closed) };
        assert_eq!(left.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(left.is_logged);
        tine.env.set_allowed("/graph/pages", true, true).unwrap();
    });
}

/// N13, Q55: a window that says nothing holds up its own last words, never what is known here already; and one that has gone
/// owes nothing any more.
#[test]
fn a_silent_window_does_not_hold_up_what_is_saved() {
    lives(|tine| {
        let (mut mine, silent) = (Row::of(tine), Row::of(tine));
        let typed = types(tine, "a", " mine");
        mine.wishes(tine, typed);
        let begun = tine.env.elapsed();
        tine.takes(Message::Given { sender: silent.me });
        tine.takes(Message::Close { patience: Duration::from_secs(3600) });
        tine.until(|t| t.env.text(A).as_deref() == Some("- one\n- two mine\n"));
        assert!(tine.closed.is_none());
        tine.takes(Message::Gone { sender: silent.me });
        tine.until(|t| t.closed.is_some());
        assert!(tine.env.elapsed() - begun < Duration::from_secs(1), "nobody is waited for who has gone");
    });
}

/// Q31: its text may stand nowhere else, so when that is cut it waits for no file, neither that of the cut nor its own, nor behind an act that
/// waits for them: it is on its page, and in the log, as soon as typed letters are.
#[test]
fn a_paste_never_waits() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        let (a, b) = (page(tine, "a"), page(tine, "b"));
        let one = a.blocks().next().unwrap();
        let seen = Seen { block: one.id, print: page::print_of(one, page::Kind::Markdown) };
        mine.wishes(tine, What::Cut(Cut { page: a.id, blocks: vec![seen], unseen: false }));
        tine.until(|t| t.env.text(A).unwrap() == "- two\n");
        for file in [A, B] {
            tine.env.put(file, "");
        }
        let moves = moves(tine);
        let waits = mine.wishes(tine, moves);
        passes(tine, SECOND);
        assert!(!mine.is_done(tine, waits));
        let at = PasteAt::Spot(Spot { page: b.id, block: b.blocks().next().unwrap().id, behind: None });
        let clip = Some(Clip { page: a.id, blocks: vec![one.id], is_mine: false });
        let wish = other
            .wishes(tine, What::Paste(Paste { at, text: "- one".into(), instead_of: None, clip, is_plain: false }));
        passes(tine, SECOND);
        assert_eq!(other.answers(tine, wish), ["done"]);
        assert_eq!(text(tine, "b"), "- three\n- one\n");
        tine.env.put(A, "- two\n- his\n");
        tine.env.put(B, "- three\n- hers\n");
        mine.until_done(tine, waits);
        assert_eq!(mine.answers(tine, waits).last().unwrap(), "done");
        passes(tine, 20 * SECOND);
        let mut b: Vec<_> = text(tine, "b").lines().map(str::to_owned).collect();
        b.sort_unstable();
        assert_eq!(
            (text(tine, "a").as_str(), b),
            ("- his\n", ["- hers", "- one", "- three", "- two"].map(str::to_owned).into())
        );
        closes(tine);
    });
}

/// Killed at any moment later than a second behind the key, while the files still don't answer and an act before it waits: the
/// pasted text is there after the next start.
#[test]
fn a_paste_is_in_the_log_at_once() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        env.put(B, "- three\n");
        let (is_due, found) = (Rc::new(Cell::new(false)), Rc::new(RefCell::new(None)));
        let (due, finds) = (is_due.clone(), found.clone());
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| t.page().is_some());
            if env.life() == 0 {
                let mut row = Row::of(&mut tine);
                for file in [A, B] {
                    env.put(file, "");
                }
                let moves = moves(&tine);
                row.wishes(&mut tine, moves);
                let b = page(&tine, "b");
                let at = PasteAt::Spot(Spot { page: b.id, block: b.blocks().next().unwrap().id, behind: None });
                let text = "- brought\n- from outside".into();
                row.wishes(&mut tine, What::Paste(Paste { at, text, instead_of: None, clip: None, is_plain: false }));
                passes(&mut tine, SECOND);
                due.set(true);
                return passes(&mut tine, 2 * SECOND);
            }
            env.put(A, "- one\n- two\n");
            env.put(B, "- three\n");
            passes(&mut tine, 20 * SECOND);
            *finds.borrow_mut() = Some(text(&tine, "b"));
        });
        sim.limits = Limits { kills: 1, in_turn: sim.limits.in_turn, ..NO_LIMITS };
        sim.run()?;
        match found.borrow().as_deref() {
            Some(text) if is_due.get() && !text.contains("- brought\n- from outside\n") => Err(format!("{text:?}")),
            _ => Ok(()),
        }
    };
    if let Some(failure) = every(&run, 1, 3000).failure {
        panic!("{failure}");
    }
}

/// In the middle of a word I ask for an act that waits. It goes back between the letters before it and those after it (T17).
#[test]
fn a_word_does_not_go_on_over_an_act_that_waits() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_being_written(tine);
        let typed = types(tine, "a", " ab");
        let typed = row.wishes(tine, typed);
        row.until_done(tine, typed);
        let moves = moves(tine);
        let moves = row.wishes(tine, moves);
        let typed = types(tine, "a", "cd");
        let typed = row.wishes(tine, typed);
        row.until_done(tine, typed);
        assert_eq!(text(tine, "a"), "- one\n- two abcd\n");
        tine.env.put(B, "- three\n- four\n");
        row.until_done(tine, moves);
        for after in ["- two ab\n", "- one\n- two ab\n", "- one\n- two\n"] {
            let undoes = row.wishes(tine, undo());
            row.until_done(tine, undoes);
            assert_eq!(text(tine, "a"), after);
        }
        closes(tine);
    });
}

/// Letters that come late, one by one, while I have typed on elsewhere: they are one word all the same, for one Undo (T10).
#[test]
fn late_letters_are_one_word() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        tine.takes(Message::Given { sender: other.me });
        let undoes = mine.wishes(tine, undo());
        let request = other.request(tine);
        let mine_since = types(tine, "a", " X");
        let since = mine.wishes(tine, mine_since);
        mine.until_done(tine, since);
        tine.takes(Message::LastNumber { sender: other.me, request, number: 4 });
        for letter in ["L", "A", "T", "E"] {
            let typed = types(tine, "b", letter);
            let number = other.wishes(tine, typed);
            other.until_done(tine, number);
        }
        mine.until_done(tine, undoes);
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n- two X\n", "- three\n"));
        closes(tine);
    });
}

/// He writes a word in one window while an Undo from the other one waits for that window. Its letters are done one by one, some
/// before he is told that it waits, some after: they are one word, and one Undo takes it (T9, T10).
#[test]
fn a_word_beside_an_undo_that_waits_is_one_step() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        let cut = types(tine, "a", " cut");
        let cut = mine.wishes(tine, cut);
        mine.until_done(tine, cut);
        tine.takes(Message::Given { sender: other.me });
        let step = Some(authority::Step(tine.authority.snapshot().revision));
        let undoes = mine.wishes(tine, What::OfCore(OfCore::Undo(UndoWhich { page: None, step })));
        let request = other.request(tine);
        for letter in [" ", "q", "8", "9", "5", "z"] {
            let typed = types(tine, "b", letter);
            let typed = other.wishes(tine, typed);
            other.until_done(tine, typed);
            passes(tine, Duration::from_millis(200));
        }
        tine.takes(Message::LastNumber { sender: other.me, request, number: 6 });
        mine.until_done(tine, undoes);
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- one\n- two\n".into(), "- three q895z\n".into()));
        let undoes = mine.wishes(tine, undo());
        mine.until_done(tine, undoes);
        assert_eq!(text(tine, "b"), "- three\n");
        closes(tine);
    });
}

/// A pause is one between two keys (T10), not between what comes of them: a busy computer parts no word, and joins none.
#[test]
fn a_pause_is_one_of_the_hand() {
    for (between_keys, on_the_way, left) in [(50, 1500, "- three\n"), (1500, 50, "- three ab\n")] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            for (n, letters) in [" ab", "cd"].into_iter().enumerate() {
                let what = types(tine, "b", letters);
                let mut wish = row.wish(tine, what);
                wish.given.pressed = Some(n as u32 * between_keys);
                row.number += 1;
                tine.takes(Message::Submit { sender: row.me, number: row.number, wish });
                row.until_done(tine, row.number);
                passes(tine, Duration::from_millis(on_the_way));
            }
            let undoes = row.wishes(tine, undo());
            row.until_done(tine, undoes);
            assert_eq!(text(tine, "b"), left);
            closes(tine);
        });
    }
}

/// Files brought by these numbers, linked behind "one".
fn attaches(tine: &Tine, numbers: &[u64]) -> What {
    let a = page(tine, "a");
    let one = a.blocks().next().unwrap();
    let at = PasteAt::Spot(Spot { page: a.id, block: one.id, behind: one.behind(3) });
    let files = numbers.iter().map(|n| Attached { number: *n, name: format!("{n}.png"), file: None }).collect();
    What::Attach(Attach { at, instead_of: None, files })
}
fn comes(tine: &mut Tine, row: &Row, number: u64, is_there: bool) {
    let file = is_there.then(|| format!("assets/{number}.png"));
    tine.takes(Message::Brought { sender: row.me, number, file });
}

/// T17: he is told at once, his row goes on, and the link comes where it was asked for, of the files that came.
#[test]
fn files_on_their_way() {
    lives(|tine| {
        let mut row = Row::of(tine);
        comes(tine, &row, 1, true); // it may be faster than the wish
        let attach = attaches(tine, &[1, 2, 3]);
        let attach = row.wishes(tine, attach);
        assert_eq!(row.answers(tine, attach), ["waits: File"]);
        let typed = types(tine, "a", " on");
        let typed = row.wishes(tine, typed);
        row.until_done(tine, typed);
        comes(tine, &row, 3, true);
        passes(tine, 60 * SECOND); // however long it takes
        assert_eq!(text(tine, "a"), "- one\n- two on\n");
        comes(tine, &row, 2, false);
        row.until_done(tine, attach);
        assert_eq!(text(tine, "a"), "- one ![](../assets/1.png)\n  ![](../assets/3.png)\n- two on\n");
        closes(tine);
    });
}

/// The window that brings them has gone, and the app brings one of them all the same.
#[test]
fn files_that_come_without_their_window() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let attach = attaches(tine, &[1, 2, 3]);
        row.wishes(tine, attach);
        comes(tine, &row, 1, true);
        tine.takes(Message::GoesWithout { sender: row.me, files: vec![2] });
        tine.takes(Message::Gone { sender: row.me });
        passes(tine, 60 * SECOND);
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        comes(tine, &row, 2, true);
        comes(tine, &row, 3, true); // of that nobody has said that it still comes
        passes(tine, SECOND);
        assert_eq!(text(tine, "a"), "- one ![](../assets/1.png)\n  ![](../assets/2.png)\n- two\n");
        closes(tine);
    });
}

/// Called off by its number: neither what was typed since nor another wish that waits is touched.
#[test]
fn files_called_off_by_number() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let (one, two) = (attaches(tine, &[1]), attaches(tine, &[2]));
        let (one, two) = (row.wishes(tine, one), row.wishes(tine, two));
        let typed = types(tine, "a", " on");
        let typed = row.wishes(tine, typed);
        row.until_done(tine, typed);
        tine.takes(Message::CallOff(Answers::Wish { sender: row.me, number: one }));
        tine.takes(Message::CallOff(Answers::Wish { sender: row.me, number: typed })); // it is done, and stays
        row.until_done(tine, one);
        assert_eq!(row.answers(tine, one), ["waits: File", "CalledOff"]);
        assert_eq!(text(tine, "a"), "- one\n- two on\n");
        comes(tine, &row, 2, true);
        row.until_done(tine, two);
        assert_eq!(text(tine, "a"), "- one ![](../assets/2.png)\n- two on\n");
        closes(tine);
    });
}

/// Deleted stays deleted: he hears where the file is, and an Undo of the deleting brings the block back as it was.
#[test]
fn files_for_a_block_that_has_gone() {
    for by_cut in [false, true] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            let attach = attaches(tine, &[1]);
            let attach = row.wishes(tine, attach);
            let a = page(tine, "a");
            let (page, one) = (a.id, a.blocks().next().unwrap());
            let blocks = vec![Seen { block: one.id, print: page::print_of(one, page::Kind::Markdown) }];
            let goes = if by_cut {
                What::Cut(Cut { page, blocks, unseen: false })
            } else {
                What::Delete(Delete { page, blocks, unseen: false })
            };
            let goes = row.wishes(tine, goes);
            row.until_done(tine, goes);
            comes(tine, &row, 1, true);
            row.until_done(tine, attach);
            assert_eq!(row.answers(tine, attach).last().unwrap(), "PlaceIsGone { files: [\"assets/1.png\"] }");
            assert_eq!(text(tine, "a"), "- two\n");
            let undoes = row.wishes(tine, undo());
            row.until_done(tine, undoes);
            assert_eq!(text(tine, "a"), "- one\n- two\n");
            closes(tine);
        });
    }
}

/// The window that brought it has gone before its block went: then the other one hears where the file lies.
#[test]
fn files_for_a_block_that_has_gone_after_their_window() {
    lives(|tine| {
        let (mut row, mut other) = (Row::of(tine), Row::of(tine));
        let attach = attaches(tine, &[1]);
        row.wishes(tine, attach);
        tine.takes(Message::GoesWithout { sender: row.me, files: vec![1] });
        tine.takes(Message::Gone { sender: row.me });
        let a = page(tine, "a");
        let one = a.blocks().next().unwrap();
        let blocks = vec![Seen { block: one.id, print: page::print_of(one, page::Kind::Markdown) }];
        let goes = other.wishes(tine, What::Delete(Delete { page: a.id, blocks, unseen: false }));
        other.until_done(tine, goes);
        comes(tine, &row, 1, true);
        tine.until(|t| t.authority.standing().waiting.is_empty());
        let heard: Vec<_> = tine.heard.iter().filter(|(_, news)| matches!(news, News::FileStays { .. })).collect();
        let why = authority::WhyThere::PlaceIsGone;
        assert_eq!(heard, [&(other.me, News::FileStays { file: "assets/1.png".into(), why })]);
        closes(tine);
    });
}

/// Nothing more can come from a window that has gone; and what comes after an Undo is linked nowhere.
#[test]
fn files_of_a_window_that_has_gone() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let attach = attaches(tine, &[1, 2]);
        row.wishes(tine, attach);
        comes(tine, &row, 1, true);
        let off = attaches(tine, &[3]);
        let off = row.wishes(tine, off);
        let undoes = row.wishes(tine, undo());
        row.until_done(tine, undoes);
        assert_eq!(row.answers(tine, off), ["waits: File", "CalledOff"]);
        comes(tine, &row, 3, true);
        tine.takes(Message::Gone { sender: row.me });
        tine.until(|t| t.authority.standing().waiting.is_empty() && text(t, "a").contains("1.png"));
        assert_eq!(text(tine, "a"), "- one ![](../assets/1.png)\n- two\n");
        closes(tine);
    });
}

/// What Undo and Redo ought to do, as a user counts: the last thing he asked for goes first, whenever it was done.
#[derive(Clone, Debug)]
struct Asked {
    /// Its place in the order of asking, or that of the Undo or Redo that moved it last.
    at: usize,
    says: Vec<String>,
    /// Of files: the wish, and those that are still on their way.
    waits: Option<(u64, Vec<u64>)>,
}

/// Letters, files that come late or never, Undo and Redo, in any order (T9, T17).
#[test]
fn undo_by_chance_beside_files_on_their_way() {
    for seed in 1..=60u64 {
        lives(move |tine| {
            let mut chance = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut below = move |n: usize| {
                chance ^= chance << 13;
                chance ^= chance >> 7;
                chance ^= chance << 17;
                (chance % n as u64) as usize
            };
            let mut row = Row::of(tine);
            let (mut done, mut undone): (Vec<Asked>, Vec<Asked>) = (vec![], vec![]);
            let mut last_file = 0;
            let mut did = vec![];
            for at in 0..30 {
                let deed = ["types", "types", "attaches", "attaches", "comes", "comes", "undoes", "undoes", "redoes"]
                    [below(9)];
                did.push(deed);
                match deed {
                    "types" => {
                        let word = format!(" w{}.", sim_signs::word(at));
                        let typed = types(tine, "a", &word);
                        let typed = row.wishes(tine, typed);
                        row.until_done(tine, typed);
                        done.push(Asked { at, says: vec![word], waits: None });
                        undone.clear();
                    }
                    "attaches" => {
                        let files: Vec<u64> = (0..=below(2)).map(|i| last_file + 1 + i as u64).collect();
                        last_file += files.len() as u64;
                        let attach = attaches(tine, &files);
                        let wish = row.wishes(tine, attach);
                        assert_eq!(row.answers(tine, wish), ["waits: File"]);
                        done.push(Asked { at, says: vec![], waits: Some((wish, files)) });
                    }
                    "comes" => {
                        let waiting: Vec<usize> = (0..done.len()).filter(|i| done[*i].waits.is_some()).collect();
                        if waiting.is_empty() {
                            continue;
                        }
                        let i = waiting[below(waiting.len())];
                        let asked = &mut done[i];
                        let (wish, files) = asked.waits.as_mut().unwrap();
                        let (wish, file) = (*wish, files.swap_remove(below(files.len())));
                        let is_there = below(4) > 0;
                        asked.says.extend(is_there.then(|| format!("/{file}.png")));
                        let is_last = files.is_empty();
                        comes(tine, &row, file, is_there);
                        if is_last {
                            row.until_done(tine, wish);
                            asked.waits = None;
                            let (at, is_nothing) = (asked.at, asked.says.is_empty());
                            if is_nothing {
                                done.remove(i);
                            } else {
                                undone.retain(|u| u.at > at);
                            }
                        }
                    }
                    "undoes" => {
                        let wish = row.wishes(tine, undo());
                        row.until_done(tine, wish);
                        let went = done.pop();
                        let answer = if went.is_some() { "done" } else { "NothingToUndo" };
                        assert_eq!(row.answers(tine, wish), [answer], "seed {seed}: {did:?}");
                        undone.extend(went.filter(|w| w.waits.is_none()).map(|w| Asked { at, ..w }));
                    }
                    _ => {
                        let wish = row.wishes(tine, What::OfCore(OfCore::Redo(UndoWhich::default())));
                        row.until_done(tine, wish);
                        let back = undone.pop();
                        let answer = if back.is_some() { "done" } else { "NothingToRedo" };
                        assert_eq!(row.answers(tine, wish), [answer], "seed {seed}: {did:?}");
                        done.extend(back.map(|b| Asked { at, ..b }));
                    }
                }
                let says = text(tine, "a");
                let wanted = done.iter().filter(|a| a.waits.is_none()).flat_map(|a| &a.says);
                let mut wanted: Vec<&str> = wanted.map(|s| &**s).collect();
                let words =
                    says.split_ascii_whitespace().filter(|w| w.starts_with('w')).flat_map(|w| w.split_inclusive('.'));
                let words = words.map(|w| format!(" {w}"));
                let links = says.split("../assets").skip(1).filter_map(|l| Some(l.split_once(')')?.0.to_owned()));
                let mut there: Vec<String> = words.chain(links).collect();
                there.sort_unstable();
                wanted.sort_unstable();
                assert_eq!(there, wanted, "seed {seed}: {did:?}");
            }
            closes(tine);
        });
    }
}

/// The paste comes first, and the window of the cut hangs: he is told and types on; the block comes with its name, in front of
/// what he has typed since. Only his "without that" makes a copy (Q72, 2).
#[test]
fn a_paste_waits_for_the_cut_of_a_window_that_hangs() {
    for says_so in [true, false] {
        lives(move |tine| {
            let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
            let (a, b) = (page(tine, "a"), page(tine, "b"));
            let one = a.blocks().next().unwrap();
            let seen = Seen { block: one.id, print: page::print_of(one, page::Kind::Markdown) };
            tine.takes(Message::Given { sender: other.me });
            let at = PasteAt::Spot(Spot { page: b.id, block: b.blocks().next().unwrap().id, behind: None });
            let clip = Some(Clip { page: a.id, blocks: vec![one.id], is_mine: false });
            let paste = mine
                .wishes(tine, What::Paste(Paste { at, text: "- one".into(), instead_of: None, clip, is_plain: false }));
            let request = other.request(tine);
            passes(tine, 5 * SECOND);
            assert_eq!(mine.answers(tine, paste), ["waits: Window"]);
            let typed = types(tine, "b", " on");
            let typed = mine.wishes(tine, typed);
            mine.until_done(tine, typed);
            assert!(!mine.is_done(tine, paste));
            if !says_so {
                tine.takes(Message::Without { sender: mine.me });
                mine.until_done(tine, paste);
            }
            let cut = other.wishes(tine, What::Cut(Cut { page: a.id, blocks: vec![seen], unseen: false }));
            tine.takes(Message::LastNumber { sender: other.me, request, number: cut });
            other.until_done(tine, cut);
            mine.until_done(tine, paste);
            assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- two\n", "- three on\n- one\n"));
            let is_the_same = page(tine, "b").blocks().any(|b| b.id == one.id);
            assert_eq!(is_the_same, says_so);
            closes(tine);
        });
    }
}

/// While it waits Tine is ended: nothing is called off, the window of the cut has the last word.
#[test]
fn a_paste_that_waits_is_done_before_the_end() {
    lives(|tine| {
        let (mut mine, mut other) = (Row::of(tine), Row::of(tine));
        let (a, b) = (page(tine, "a"), page(tine, "b"));
        let one = a.blocks().next().unwrap();
        let seen = Seen { block: one.id, print: page::print_of(one, page::Kind::Markdown) };
        tine.takes(Message::Given { sender: other.me });
        let at = PasteAt::Spot(Spot { page: b.id, block: b.blocks().next().unwrap().id, behind: None });
        let clip = Some(Clip { page: a.id, blocks: vec![one.id], is_mine: false });
        mine.wishes(tine, What::Paste(Paste { at, text: "- one".into(), instead_of: None, clip, is_plain: false }));
        let request = other.request(tine);
        passes(tine, 5 * SECOND);
        tine.takes(Message::Close { patience: Duration::from_secs(3600) });
        passes(tine, 5 * SECOND);
        assert_eq!(tine.closed, None);
        let cut = other.wishes(tine, What::Cut(Cut { page: a.id, blocks: vec![seen], unseen: false }));
        tine.takes(Message::LastNumber { sender: other.me, request, number: cut });
        let last = other.request(tine);
        tine.takes(Message::LastNumber { sender: other.me, request: last, number: cut });
        tine.until(|t| t.closed.is_some());
        assert_eq!(
            (tine.env.text(A).unwrap().as_str(), tine.env.text(B).unwrap().as_str()),
            ("- two\n", "- three\n- one\n")
        );
    });
}

/// Q72, 4: neither the log nor the files can be written. Before Tine ends that is known, with the pages; when there is space
/// again nothing is left to be told.
#[test]
fn what_is_neither_in_a_file_nor_in_the_log_is_known_before_the_end() {
    lives(|tine| {
        let mut mine = Row::of(tine);
        for drive in ["/", "/home"] {
            tine.env.set(drive, |s| s.space = Some(0));
        }
        let long = " mine".repeat(3000); // more than is left in the log
        let typed = types(tine, "a", &long);
        mine.wishes(tine, typed);
        tine.takes(Message::Hurry);
        tine.until(|t| t.authority.at_the_end().cannot_log);
        let end = tine.authority.at_the_end();
        assert_eq!(end.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(!end.is_logged);
        for drive in ["/", "/home"] {
            tine.env.set(drive, |s| s.space = None);
        }
        tine.until(|t| t.authority.at_the_end().pages.is_empty());
        assert_eq!(tine.env.text(A).unwrap(), format!("- one\n- two{long}\n"));
        closes(tine);
    });
}
