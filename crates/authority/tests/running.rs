//! The authority with its threads, over the real store and a real folder, with windows as they are.
mod whole;

use acts::{FieldRow, RenameField};
use authority::{
    Add, Changed, Clip, Closed, Complete, Cut, Delete, Expects, Instead, Leave, Letters, Move, News, OfCore, Paste,
    PasteAt, Place as To, PutBack, Reason, Refused, Run, Running, SetState, SplitLines, Spot, Told, UndoWhich, What,
    Who,
};
use near::Caret;
use page::{Boxed, Chosen, ReadOnly, State};
use std::process::Command;
use std::time::{Duration, Instant};
use whole::{Place, Window};

const LONG: Duration = Duration::from_secs(10);
const LAST: UndoWhich = UndoWhich { page: None, step: None };

#[test]
fn letters_go_into_the_file_and_come_back() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    assert_eq!(window.shows(), "- one\n- two\n");
    window.goes("one|");
    window.writes(" and more");
    window.enters();
    window.writes("between");
    window.settles();
    assert_eq!(window.shows(), "- one and more\n- between\n- two\n");
    place.waits_for("pages/a.md", "- one and more\n- between\n- two\n");
    assert_eq!(graph.close(LONG), Closed::Saved);

    let graph = place.open();
    assert_eq!(Window::on(&graph, "a").shows(), "- one and more\n- between\n- two\n");
    assert_eq!(graph.close(LONG), Closed::Saved);
}

#[test]
fn closing_saves_what_was_typed_last() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    window.writes("!");
    let closing = std::thread::spawn({
        let graph = graph.clone();
        move || graph.close(LONG)
    });
    while !closing.is_finished() {
        window.hears_what_comes();
    }
    assert_eq!(closing.join().unwrap(), Closed::Saved);
    assert_eq!(place.text("pages/a.md"), "- one!\n");
}

#[test]
fn a_page_begins_with_its_first_letter() {
    let place = Place::new(&[]);
    let graph = place.open();
    let mut window = Window::on(&graph, "new page");
    assert_eq!(window.shows(), "? \n");
    std::thread::sleep(Duration::from_millis(400));
    assert!(!place.has("pages/new page.md"));
    window.goes("|");
    window.writes("words");
    window.settles();
    place.waits_for("pages/new page.md", "- words\n");
}

/// W7: as the window tells it that an act of its own changed a page which it doesn't show.
#[test]
fn a_page_that_is_not_shown_has_its_name() {
    let place = Place::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- two\n")]);
    let graph = place.open();
    let b = Window::on(&graph, "a").page("b");
    let asking = graph.connect();
    graph.name_of(asking.hello.sender, b);
    assert_eq!(asking.news.recv_timeout(LONG), Ok(News::Named { name: "b".into(), page: b }));
}

#[test]
fn two_windows_show_the_same() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n")]);
    let graph = place.open();
    let (mut left, mut right) = (Window::on(&graph, "a"), Window::on(&graph, "a"));
    left.goes("one|");
    right.goes("two|");
    left.writes(" left");
    right.writes(" right");
    left.waits_for("- one left\n- two right\n");
    right.waits_for("- one left\n- two right\n");
    place.waits_for("pages/a.md", "- one left\n- two right\n");
}

/// Whoever works out answers hears of every change, and which of them were only letters (15, F4).
#[test]
fn watchers_hear_of_changes() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    while graph.snapshot().reading {
        std::thread::sleep(Duration::from_millis(5));
    }
    let (changes, before) = (graph.changes(), graph.snapshot().revision);
    window.goes("one|");
    window.writes("!");
    window.settles();
    let change = changes.recv_timeout(LONG).unwrap();
    let page = graph.snapshot().pages.iter().next().unwrap().id;
    assert_eq!(change, Changed { by_letters: true, reading: false, pages: vec![page], unsaved: vec![page] });
    assert_eq!(graph.snapshot().revision, before + 1);
    window.enters();
    window.settles();
    assert!(!changes.recv_timeout(LONG).unwrap().by_letters);
    place.waits_for("pages/a.md", "- one!\n-\n");
    while changes.try_recv().is_ok() {}
    place.put("pages/a.md", "- theirs\n");
    assert!(!changes.recv_timeout(LONG).unwrap().by_letters);
    assert_eq!(graph.close(LONG), Closed::Saved);
    while let Ok(change) = changes.try_recv() {
        assert!(!change.by_letters);
    }
    assert!(changes.recv_timeout(LONG).is_err(), "it ends with the graph");
}

#[test]
fn a_move_over_two_files_and_its_undo() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n\t- child\n"), ("pages/b.md", "- bee\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    let (from, to) = (a.near.page(1).unwrap().page, b.near.page(1).unwrap().page);
    let blocks = vec![a.at("two|").block];
    let after = Some(b.at("bee|").block);
    a.wishes(What::Move(Move { page: from, blocks, to: To { page: to, under: None, after } }));
    a.waits_for("- one\n");
    b.waits_for("- bee\n- two\n\t- child\n");
    assert_eq!(a.refused, []);
    place.waits_for("pages/a.md", "- one\n");
    place.waits_for("pages/b.md", "- bee\n- two\n\t- child\n");
    a.wishes(What::OfCore(OfCore::Undo(LAST)));
    a.waits_for("- one\n- two\n\t- child\n");
    b.waits_for("- bee\n");
    a.wishes(What::OfCore(OfCore::Redo(LAST)));
    b.waits_for("- bee\n- two\n\t- child\n");
    assert_eq!(graph.close(LONG), Closed::Saved);
    assert_eq!(place.text("pages/a.md"), "- one\n");
}

/// S106, S125: from a Markdown page to an Org page. What somebody has put under the block meanwhile comes back with it.
#[test]
fn a_move_is_undone_after_a_child_was_added_there() {
    let place = Place::new(&[("pages/Farm.md", "- cow\n- **goat**\n"), ("pages/Sold.org", "* hen\n")]);
    let graph = place.open();
    let (mut mine, mut his) = (Window::on(&graph, "Farm"), Window::on(&graph, "Sold"));
    let (from, to) = (mine.near.pages()[0], his.near.pages()[0]);
    let goat = mine.at("**goat**|").block;
    let after = Some(his.at("hen|").block);
    mine.wishes(What::Move(Move { page: from, blocks: vec![goat], to: To { page: to, under: None, after } }));
    let sold = "* hen\n* *goat*\n";
    place.waits_for("pages/Sold.org", sold);
    place.waits_for("pages/Farm.md", "- cow\n");
    his.until("the goat", |w| w.shows().contains("goat"));
    let under = To { page: to, under: Some(goat), after: None };
    his.wishes(What::Add(Add { page: to, place: Some(under), text: "* kid".into(), author: None, sent: None }));
    place.waits_for("pages/Sold.org", &format!("{sold}** kid\n"));
    mine.settles();
    mine.wishes(What::OfCore(OfCore::Undo(UndoWhich { page: Some(from), step: None })));
    mine.settles();
    assert_eq!(graph.close(LONG), Closed::Saved);
    let files = [place.text("pages/Farm.md"), place.text("pages/Sold.org")];
    assert_eq!([files.concat().matches("goat").count(), files.concat().matches("kid").count()], [1, 1], "{files:?}");
    assert!(files[0].contains("goat") || !mine.refused.is_empty(), "{files:?}");
    println!("{files:?} {:?}", mine.refused);
}

/// C11, T3: the paste comes first, while the cut is on its way from another window.
#[test]
fn a_paste_of_what_another_window_has_cut() {
    let id = "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let place = Place::new(&[("pages/a.md", &format!("- one\n  {id}\n\t- child\n- tw\n")), ("pages/b.md", "- bee\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    a.goes("tw|");
    a.writes("o");
    b.goes("bee|");
    let (from, to) = (a.near.pages()[0], b.near.pages()[0]);
    let copied = a.near.copied(1, &[a.at("one|").block]).unwrap();
    assert_eq!(copied.text, "- one\n\t- child");
    let clip = Clip { is_mine: false, ..copied.clip };
    let at = PasteAt::Spot(Spot { page: to, block: b.at("bee|").block, behind: None });
    a.is_given_a_key();
    b.wishes(What::Paste(Paste { at, text: copied.text, instead_of: None, clip: Some(clip), is_plain: false }));
    std::thread::sleep(Duration::from_millis(100));
    a.wishes(What::Cut(Cut { page: from, blocks: a.near.seen(1, &[a.at("one|").block]), unseen: false }));
    a.waits_for("- two\n");
    b.waits_for("- bee\n- one\n\t- child\n");
    b.settles();
    a.settles();
    place.waits_for("pages/a.md", "- two\n");
    place.waits_for("pages/b.md", &format!("- bee\n- one\n  {id}\n\t- child\n"));
    b.wishes(What::OfCore(OfCore::Undo(LAST)));
    b.waits_for("- bee\n");
    a.wishes(What::OfCore(OfCore::Undo(LAST)));
    a.waits_for("- one\n\t- child\n- two\n");
    place.waits_for("pages/a.md", &format!("- one\n  {id}\n\t- child\n- two\n"));
}

/// C11: what a window sends for a block after it was cut brings no part of it back; its letters are kept (T14).
#[test]
fn what_comes_after_a_cut_wakes_nothing() {
    let place = Place::new(&[("pages/a.md", "- one\n\t- child\n- two\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "a"));
    b.goes("one|");
    b.settles();
    a.wishes(What::Cut(Cut { page: a.near.pages()[0], blocks: a.near.seen(1, &[a.at("one|").block]), unseen: false }));
    a.settles();
    b.pastes(" late", 1);
    b.settles();
    b.enters();
    b.writes("new");
    b.settles();
    a.hears_what_comes();
    assert_eq!(a.shows(), "- two\n");
    place.waits_for("pages/a.md", "- two\n");
    b.asks_for_kept_texts();
    b.until("what is kept", |w| !w.kept.is_empty());
    let kept: String = b.kept.iter().map(|t| t.text.as_str()).collect();
    assert!(kept.contains(" late") && ["n", "e", "w"].iter().all(|l| kept.contains(l)), "{:?}", b.kept);
    assert!(b.told.iter().any(|t| matches!(t, Told::Kept { .. })), "{:?}", b.told);
    a.wishes(What::OfCore(OfCore::Undo(LAST)));
    a.waits_for("- one\n\t- child\n- two\n");
    place.waits_for("pages/a.md", "- one\n\t- child\n- two\n");
}

/// The same after a deletion (Q-after-a-cut): it would come back without its child.
#[test]
fn what_comes_after_a_deletion_wakes_nothing() {
    let place = Place::new(&[("pages/a.md", "- one\n\t- child\n- two\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "a"));
    b.goes("one|");
    b.settles();
    a.wishes(What::Delete(Delete {
        page: a.near.pages()[0],
        blocks: a.near.seen(1, &[a.at("one|").block]),
        unseen: false,
    }));
    a.settles();
    b.pastes(" late", 1);
    b.settles();
    b.enters();
    b.writes("new");
    b.settles();
    a.hears_what_comes();
    assert_eq!(a.shows(), "- two\n");
    place.waits_for("pages/a.md", "- two\n");
    b.asks_for_kept_texts();
    b.until("what is kept", |w| !w.kept.is_empty());
    let kept: String = b.kept.iter().map(|t| t.text.as_str()).collect();
    assert!(kept.contains(" late") && ["n", "e", "w"].iter().all(|l| kept.contains(l)), "{:?}", b.kept);
    assert!(b.told.iter().any(|t| matches!(t, Told::Kept { .. })), "{:?}", b.told);
    a.wishes(What::OfCore(OfCore::Undo(LAST)));
    a.waits_for("- one\n\t- child\n- two\n");
    place.waits_for("pages/a.md", "- one\n\t- child\n- two\n");
}

/// C11: the page of the cut loses nothing by the paste, so whether its file can be written does not matter.
#[test]
fn a_paste_does_not_wait_for_the_file_of_the_cut() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- bee\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    b.goes("bee|");
    let copied = a.near.copied(1, &[a.at("one|").block]).unwrap();
    a.wishes(What::Cut(Cut { page: a.near.pages()[0], blocks: a.near.seen(1, &[a.at("one|").block]), unseen: false }));
    a.settles();
    place.waits_for("pages/a.md", "- two\n");
    place.allows("pages/a.md", 0o444);
    let at = PasteAt::Spot(Spot { page: b.near.pages()[0], block: b.at("bee|").block, behind: None });
    b.wishes(What::Paste(Paste { at, text: copied.text, instead_of: None, clip: Some(copied.clip), is_plain: false }));
    b.settles();
    assert_eq!((b.shows().as_str(), &b.refused[..]), ("- bee\n- one\n", &[][..]));
    place.waits_for("pages/b.md", "- bee\n- one\n");
}

/// S107: "this page only" on the page of the cut, after the paste: the blocks stand on one of the two pages, always.
#[test]
fn a_cut_is_undone_only_after_its_paste() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- bee\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    b.goes("bee|");
    let copied = a.near.copied(1, &[a.at("one|").block]).unwrap();
    let page = a.near.pages()[0];
    a.wishes(What::Cut(Cut { page, blocks: a.near.seen(1, &[a.at("one|").block]), unseen: false }));
    a.settles();
    let at = PasteAt::Spot(Spot { page: b.near.pages()[0], block: b.at("bee|").block, behind: None });
    b.wishes(What::Paste(Paste { at, text: copied.text, instead_of: None, clip: Some(copied.clip), is_plain: false }));
    b.waits_for("- bee\n- one\n");
    b.goes("bee|");
    b.writes("!");
    b.settles();
    let only_here = || What::OfCore(OfCore::Undo(UndoWhich { page: Some(page), step: None }));
    a.wishes(only_here());
    a.settles();
    b.hears_what_comes();
    assert_eq!((a.shows().as_str(), b.shows().as_str()), ("- two\n", "- bee!\n- one\n"));
    let other = b.near.page(1).unwrap();
    assert_eq!(a.refused, [Reason::NewerStep { page: other.page, name: other.name.clone() }]);
    b.wishes(What::OfCore(OfCore::Undo(LAST)));
    a.wishes(only_here());
    b.waits_for("- bee\n");
    a.wishes(only_here());
    a.waits_for("- one\n- two\n");
}

/// S062: nobody is told of it while the clipboard has it. After he has closed Tine himself he can paste it still, until he
/// cuts or copies something else.
#[test]
fn the_last_cut_is_kept_in_silence() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n- three\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.asks_for_kept_texts();
    for (words, left) in [("one", "- two\n- three\n"), ("two", "- three\n")] {
        window.goes(&format!("{words}|"));
        let (page, block) = (window.near.pages()[0], window.at(&format!("{words}|")).block);
        window.wishes(What::Cut(Cut { page, blocks: window.near.seen(1, &[block]), unseen: false }));
        place.waits_for("pages/a.md", left);
    }
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    place.waits_for("pages/a.md", "- two\n- three\n");
    window.wishes(What::OfCore(OfCore::Redo(LAST)));
    place.waits_for("pages/a.md", "- three\n");
    std::thread::sleep(std::time::Duration::from_secs(1));
    window.settles();
    assert_eq!((window.kept.len(), graph.standing().kept_texts), (0, 0));
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.asks_for_kept_texts();
    window.settles();
    assert_eq!((window.kept.len(), graph.standing().kept_texts), (0, 0));
    assert_eq!(graph.last_cut().as_deref(), Some("- two\n"));
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.settles();
    assert_eq!(graph.last_cut().as_deref(), Some("- two\n"), "also if he has done nothing");
    window.goes("three|");
    let (page, block) = (window.near.pages()[0], window.at("three|").block);
    window.wishes(What::Cut(Cut { page, blocks: window.near.seen(1, &[block]), unseen: false }));
    place.waits_for("pages/a.md", "\n");
    assert_eq!(graph.last_cut(), None, "this one is on the clipboard");
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.settles();
    assert_eq!(graph.last_cut().as_deref(), Some("- three\n"));
    graph.copied();
    let until = std::time::Instant::now() + LONG;
    while graph.last_cut().is_some() {
        assert!(std::time::Instant::now() < until, "what is copied replaces it");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.settles();
    assert_eq!((graph.last_cut(), graph.standing().kept_texts), (None, 0));
}

/// P2: a file whose lines, blanks and depths are not after our habits is, after an Undo, as it was to the byte.
#[test]
fn undo_gives_the_file_its_form_back() {
    let odd = "*  no block\n\n- a\nlazy\n   more\n\n  - b\n- c";
    let after = |does: fn(&mut Window), between| {
        let place = Place::new(&[("pages/a.md", odd)]);
        let graph = place.open();
        let mut window = Window::on(&graph, "a");
        does(&mut window);
        place.waits_for("pages/a.md", between);
        window.wishes(What::OfCore(OfCore::Undo(LAST)));
        place.waits_for("pages/a.md", odd);
    };
    let deletes = |w: &mut Window| {
        let (page, gone) = (w.near.pages()[0], [w.at("a\nlazy\n more|").block, w.at("b|").block]);
        w.wishes(What::Delete(Delete { page, blocks: w.near.seen(1, &gone), unseen: false }));
        w.waits_for("= *  no block\n- c\n");
    };
    after(deletes, "*  no block\n\n- c");
    let writes = |w: &mut Window| {
        w.goes("a\nla|zy\n more");
        w.writes("x");
        w.settles();
    };
    after(writes, "*  no block\n\n- a\n  laxzy\n   more\n\n  - b\n- c");
}

#[test]
fn lines_become_blocks_and_one_undo_makes_them_one_again() {
    let before = "- z\n- milk\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n  eggs\n\n    flour\n\t- child\n";
    let place = Place::new(&[("pages/a.md", before)]);
    let graph = place.open();
    let (mut window, mut other) = (Window::on(&graph, "a"), Window::on(&graph, "a"));
    let one = window.shows();
    let page = window.near.pages()[0];
    window.goes("milk\neg|gs\n\n  flour");
    let block = window.at("milk\neg|gs\n\n  flour").block;
    window.wishes(What::SplitLines(SplitLines { page, block }));
    let apart = "- z\n- milk\n\t- child\n- eggs\n- flour\n";
    assert_eq!(window.shows(), apart, "at once");
    assert!(window.stands_at("eg|gs"));
    other.waits_for(apart);
    place.waits_for(
        "pages/a.md",
        "- z\n- milk\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t- child\n- eggs\n- flour\n",
    );
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for(&one);
    assert!(window.stands_at("milk\neg|gs\n\n  flour"));
    other.waits_for(&one);
    place.waits_for("pages/a.md", before);
    window.wishes(What::OfCore(OfCore::Redo(LAST)));
    window.waits_for(apart);
    assert!(window.stands_at("eg|gs"));
    // what was typed since goes first
    window.goes("eggs|");
    window.writes("!");
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for(apart);
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for(&one);
    window.settles();
    assert_eq!(window.refused, []);
}

/// His version comes with new blocks, but the page keeps its own.
#[test]
fn what_he_wrote_keeps_its_form_when_we_write_on() {
    let place = Place::new(&[("pages/a.md", "- a\nlazy\n- b\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    place.put("pages/a.md", "- a\nlazy\n- b\n- c\nlazy too\n");
    window.waits_for("- a/lazy\n- b\n- c/lazy too\n");
    window.goes("b|");
    window.writes("x");
    place.waits_for("pages/a.md", "- a\nlazy\n- bx\n- c\nlazy too\n");
}

/// The page has only what we moved onto it, and he writes into that.
#[test]
fn he_writes_into_a_block_that_came_from_another_page() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- bee\n")]);
    let graph = place.open();
    let (mut a, mut b) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    let (on_a, on_b) = (a.near.page(1).unwrap().page, b.near.page(1).unwrap().page);
    let (two, bee) = (a.at("two|").block, b.at("bee|").block);
    b.wishes(What::Move(Move { page: on_b, blocks: vec![bee], to: To { page: on_a, under: None, after: None } }));
    a.waits_for("- bee\n- one\n- two\n");
    place.waits_for("pages/b.md", "\n");
    a.wishes(What::Move(Move { page: on_a, blocks: vec![two], to: To { page: on_b, under: None, after: None } }));
    b.waits_for("- two\n");
    place.waits_for("pages/b.md", "- two\n");
    place.put("pages/b.md", "- two more\n");
    b.waits_for("- two more\n");
    assert_eq!(graph.close(LONG), Closed::Saved);
    assert_eq!((place.text("pages/a.md"), place.text("pages/b.md")), ("- bee\n- one\n".into(), "- two more\n".into()));
}

/// Whoever writes in it shows only the page it left, and names it by that; the other one shows only the page it is on (N7).
#[test]
fn a_block_goes_on_being_written_where_another_window_shows_it() {
    let place = Place::new(&[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- three\n")]);
    let graph = place.open();
    let (mut writer, mut reader) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    writer.goes("two|");
    let mut mover = Window::on(&graph, "a");
    let (page, to) = (mover.page("a"), mover.page("b"));
    let blocks = vec![mover.at("two|").block];
    mover.wishes(What::Move(Move { page, blocks, to: To { page: to, under: None, after: None } }));
    reader.waits_for("- two\n- three\n");
    writer.hears_what_comes();
    writer.writes("!");
    reader.waits_for("- two!\n- three\n");
    writer.erases();
    reader.waits_for("- two\n- three\n");
    assert_eq!(graph.close(LONG), Closed::Saved);
}

#[test]
fn every_window_hears_the_name_that_a_title_gives() {
    let place = Place::new(&[("pages/a.md", "title:: Ann\n\n- one\n")]);
    let graph = place.open();
    let (mut me, mut you) = (Window::on(&graph, "Ann"), Window::on(&graph, "Ann"));
    me.goes("title:: Ann|");
    me.writes("a");
    for window in [&mut me, &mut you] {
        window.until("the name", |w| w.near.page(1).is_some_and(|p| p.name == "Anna"));
    }
    assert_eq!(graph.close(LONG), Closed::Saved);
}

/// A page gets its file with its first letter, here one in Org: from then on `*so*` is bold and no more slanted (N7).
#[test]
fn every_window_hears_which_file_a_page_gets() {
    let place = Place::new(&[("logseq/config.edn", "{:preferred-format \"Org\"}\n")]);
    let graph = place.open();
    let (mut me, mut you) = (Window::on(&graph, "new"), Window::on(&graph, "new"));
    me.goes("|");
    me.writes("*so*");
    you.until("the letters", |w| w.shows() == "- *so*\n");
    me.settles();
    let mut fresh = Window::on(&graph, "new");
    fresh.waits_for("- *so*\n");
    let marks = |w: &Window| w.near.marks(w.at("*so*|").section, w.at("*so*|").block);
    assert_eq!(marks(&me), marks(&fresh), "in the window that writes");
    assert_eq!(marks(&you), marks(&fresh), "in the other one");
    assert_eq!(graph.close(LONG), Closed::Saved);
}

#[test]
fn undo_takes_back_words_and_then_a_new_line() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("on|e");
    window.enters();
    window.writes("x");
    window.settles();
    assert_eq!(window.shows(), "- on\n- xe\n");
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for("- on\n- e\n");
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for("- one\n");
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.until("no", |w| !w.refused.is_empty());
    assert_eq!(window.refused, [authority::Reason::NothingToUndo]);
    window.wishes(What::OfCore(OfCore::Redo(LAST)));
    window.waits_for("- on\n- e\n");
}

/// T11: also if there is no step it belongs to.
#[test]
fn a_leave_takes_nothing_away_that_can_be_redone() {
    let place = Place::new(&[("pages/a.md", "- one\n- NOW two\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    let (page, block) = (window.page("a"), window.at("NOW two|").block);
    window.wishes(What::Add(Add { page, place: None, text: "- new".into(), author: None, sent: None }));
    window.settles();
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.settles();
    window.wishes(What::Leave(Leave { page, block, state: None, astray: 0 }));
    window.settles();
    window.wishes(What::OfCore(OfCore::Redo(LAST)));
    window.settles();
    assert!(window.shows().contains("- new\n"), "{}", window.shows());
}

/// Undo takes away the block that the cursor is in: the cursor goes to the row above, or into the empty row (W5, W7).
#[test]
fn undo_of_a_new_block_takes_the_cursor_out_of_it() {
    let hidden = "- one\n  id:: 65f0c1d2-0000-4000-8000-000000000001\n";
    let folded = "- up\n  collapsed:: true\n\t- in\n";
    let place = Place::new(&[("pages/a.md", hidden), ("pages/b.md", folded), ("pages/c.md", "")]);
    let graph = place.open();
    for (name, row_above) in [("a", "one|"), ("b", "up|"), ("c", "|")] {
        let mut window = Window::on(&graph, name);
        let (page, before) = (window.page(name), window.shows());
        window.wishes(What::Add(Add { page, place: None, text: "- new".into(), author: None, sent: None }));
        window.until("the block", |w| w.shows().contains("new"));
        window.goes("new|");
        window.wishes(What::OfCore(OfCore::Undo(LAST)));
        window.until("that it is gone", |w| !w.shows().contains("new"));
        assert_eq!(window.shows(), before);
        assert!(window.stands_at(row_above), "{name}: {before}");
        window.writes("x");
        window.settles();
        assert_eq!(window.shows().matches('x').count(), 1, "{}", window.shows());
    }
    assert_eq!(graph.close(LONG), Closed::Saved);
}

/// The row after each Undo until nothing is left to undo, and then after each Redo.
fn there_and_back(window: &mut Window) -> (Vec<String>, Vec<String>) {
    let mut all = |what: fn(UndoWhich) -> What| {
        let mut rows = vec![];
        while window.refused.is_empty() {
            window.wishes(what(LAST));
            window.settles();
            rows.push(window.shows().trim_start_matches("- ").trim_end_matches('\n').to_owned());
        }
        let [authority::Reason::NothingToUndo | authority::Reason::NothingToRedo] = window.refused[..] else {
            panic!("{:?}", window.refused)
        };
        window.refused.clear();
        rows.pop(); // it was refused
        rows
    };
    (all(|w| What::OfCore(OfCore::Undo(w))), all(|w| What::OfCore(OfCore::Redo(w))))
}

/// Writes behind `one`; `<` is Backspace.
fn written(keys: &str) -> (Vec<String>, Vec<String>) {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    for key in keys.chars() {
        if key == '<' { window.erases() } else { window.writes(&key.to_string()) }
    }
    window.settles();
    there_and_back(&mut window)
}

#[test]
fn undo_takes_back_word_by_word_what_was_typed_without_a_pause() {
    let (back, forth) = written(" eggs, milk  and flour");
    assert_eq!(back, ["one eggs, milk  and", "one eggs, milk", "one eggs,", "one"]);
    assert_eq!(forth, ["one eggs,", "one eggs, milk", "one eggs, milk  and", "one eggs, milk  and flour"]);
}

#[test]
fn a_slip_corrected_at_once_goes_with_its_word() {
    assert_eq!(written(" two wrold<<<<orld x").0, ["one two world", "one two", "one"]);
    assert_eq!(written(" two bad<<<good").0, ["one two", "one"]);
}

#[test]
fn letters_erased_come_back_together() {
    assert_eq!(written(" two three<<<<<<<<").0, ["one two three", "one two", "one"]);
    assert_eq!(written(" two three<<<<<<<<our").0, ["one t", "one two three", "one two", "one"]);
    // not what I had typed just now
    assert_eq!(written("<<x").0, ["o", "one"]);
}

#[test]
fn what_is_typed_after_an_undo_is_a_step_of_its_own() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    window.writes(" two three");
    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    window.waits_for("- one two\n");
    window.goes("one two|");
    window.writes("s");
    window.settles();
    assert_eq!(there_and_back(&mut window).0, ["one two", "one"]);
}

/// What was typed to find something to do, and what was done then: one step (16, W12).
#[test]
fn what_is_chosen_from_the_menu_of_commands_is_one_step() {
    type Then = fn(Spot) -> What;
    let quote = |at: Spot| {
        let letters = Letters { page: at.page, block: at.block, runs: vec![] };
        What::Complete(Complete { at, letters, into: Chosen::Box(Boxed::Quote), with_blank: false })
    };
    let task = |at: Spot| What::SetState(SetState { page: at.page, blocks: vec![at.block], state: Some(State::Todo) });
    let cases: [(Then, &str, &str); 2] = [(quote, "one /#+BEGIN_QUOTE/", "/#+END_QUOTE"), (task, "TODO one ", "")];
    for (then, before, behind) in cases {
        let place = Place::new(&[("pages/a.md", "- one\n")]);
        let graph = place.open();
        let mut window = Window::on(&graph, "a");
        window.goes("one|");
        window.writes(" /do");
        let begun = window.near.begun(false).expect("something to do is begun");
        let part = window.near.part(begun.from, begun.to).unwrap();
        let spot = window.near.spot(Caret { at: begun.to, ..begun.from }).unwrap();
        window.wishes(What::Instead(Instead { letters: part.letters, then: Box::new(then(spot)) }));
        window.writes("said");
        window.settles();
        let (back, forth) = there_and_back(&mut window);
        assert_eq!(back, [format!("{before}{behind}"), "one /do".to_owned(), "one".to_owned()]);
        assert_eq!(forth.last().unwrap(), &format!("{before}said{behind}"));
    }
}

#[test]
fn a_paste_is_one_step_and_no_part_of_the_typing_round_it() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    window.writes("s");
    window.pastes("two three four", 1);
    window.pastes("five", 2);
    window.writes("x");
    window.settles();
    let (back, forth) = there_and_back(&mut window);
    assert_eq!(back, ["onestwo three fourfive", "onestwo three four", "ones", "one"]);
    assert_eq!(forth.last().unwrap(), "onestwo three fourfivex");
}

/// ` [[fe`, and the page chosen for it.
fn links_to_ferry(window: &mut Window) {
    window.writes(" [[fe");
    let begun = window.near.begun(false).expect("a link is begun");
    let part = window.near.part(begun.from, begun.to).unwrap();
    let into = Chosen::Page("Ferry".to_owned());
    window.wishes(What::Complete(Complete { at: part.at, letters: part.letters, into, with_blank: false }));
}

#[test]
fn a_completed_link_is_one_step_and_no_part_of_the_typing_round_it() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    links_to_ferry(&mut window);
    window.writes("!");
    window.settles();
    let (back, forth) = there_and_back(&mut window);
    assert_eq!(back, ["one [[Ferry]]", "one [[fe", "one"]);
    assert_eq!(forth.last().unwrap(), "one [[Ferry]]!");
}

/// The link is one run of letters; what was written into its middle and taken back parts it no more.
#[test]
fn a_completed_link_is_undone_also_after_something_in_its_middle() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    links_to_ferry(&mut window);
    window.goes("one [[Fer|ry]]");
    window.writes("x");
    window.settles();
    let (back, forth) = there_and_back(&mut window);
    assert_eq!(back, ["one [[Ferry]]", "one [[fe", "one"]);
    assert_eq!(forth.last().unwrap(), "one [[Ferxry]]");
}

#[test]
fn what_is_removed_here_and_written_again_stands_the_second_time() {
    let place = Place::new(&[("pages/a.md", "- bread\n- milk\n- salt\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    let (page, milk) = (window.near.pages()[0], window.at("milk|").block);
    window.wishes(What::Delete(Delete { page, blocks: window.near.seen(1, &[milk]), unseen: false }));
    place.waits_for("pages/a.md", "- bread\n- salt\n");
    window.told.clear();
    // it may be a stale copy (D8)
    place.put("pages/a.md", "- bread\n- milk\n- salt\n");
    window.until("a notice", |w| w.told == [Told::Kept { page }]);
    place.waits_for("pages/a.md", "- bread\n- salt\n");
    assert_eq!(window.shows(), "- bread\n- salt\n");
    // who writes it again means it (D7)
    place.put("pages/a.md", "- bread\n- milk\n- salt\n");
    window.waits_for("- bread\n- milk\n- salt\n");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(place.text("pages/a.md"), "- bread\n- milk\n- salt\n");
}

#[test]
fn a_block_changed_here_stays_when_he_removes_it_and_that_is_told() {
    let place = Place::new(&[("pages/a.md", "- bread\n- draft intro\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("draft intro|");
    window.writes(" properly");
    place.put("pages/a.md", "- bread\n");
    let (page, there) = (window.near.pages()[0], window.at("draft intro properly|"));
    let stayed = Told::Stayed { page, blocks: vec![there.block] };
    window.until("a notice", |w| w.told == [stayed.clone()]);
    assert_eq!(window.shows(), "- bread\n- draft intro properly\n");
    place.waits_for("pages/a.md", "- bread\n- draft intro properly\n");
}

/// A table there may have rows of any page, and somebody may write in that column.
#[test]
fn a_column_renamed_here_is_told_in_a_window_that_shows_none_of_its_pages() {
    let place = Place::new(&[("pages/a.md", "- work\n\t- one\n\t  owner:: Ivo\n"), ("pages/b.md", "- there\n")]);
    let graph = place.open();
    let (mut me, mut you) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    let page = me.near.pages()[0];
    let rows = vec![FieldRow { page, block: Some(me.at("one|\nowner:: Ivo").block) }];
    let (old, new) = ("owner".into(), "lead".into());
    me.wishes(What::RenameField(RenameField { rows, old, new, page, block: me.at("work|").block }));
    you.until("it is told", |w| matches!(&w.told[..], [Told::FieldRenamed { .. }]));
    assert_eq!(graph.close(LONG), Closed::Saved);
}

#[test]
fn a_command_hears_when_it_is_in_the_file() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let page = Window::on(&graph, "a").near.page(1).unwrap().page;
    let command = graph.connect_command();
    let last = graph.snapshot().pages.get(page).unwrap().blocks().last().unwrap().id;
    let to = Some(To { page, under: None, after: Some(last) });
    let text = "- added\n\t- below".to_owned();
    let what = What::Add(Add { page, place: to, text, author: None, sent: None });
    let wish = command.wish(what, Who::Program, Expects::Nothing);
    let me = command.hello.sender;
    graph.ask_for(me, 1, wish.clone());
    let mut heard = vec![];
    while !matches!(heard.last(), Some(News::InFiles { .. })) {
        heard.push(command.news.recv_timeout(LONG).unwrap());
    }
    assert!(matches!(&heard[..], [News::Accepted(_), News::InFiles { ticket: 1, all: true, .. }]), "{heard:?}");
    assert_eq!(place.text("pages/a.md"), "- one\n- added\n\t- below\n");
    // asked once more, also after a restart, it is not done twice
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    assert!(graph.answered(me, 1).is_some());
    assert!(graph.answered(me, 2).is_none());
}

/// A fault of ours: nobody goes on typing into nothing.
#[test]
fn if_it_breaks_down_every_stream_ends() {
    if !has_fault("if_it_breaks_down_every_stream_ends", "TINE_TEST_FAULT", "poison") {
        return;
    }
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    window.writes("!");
    window.settles();
    place.waits_for("pages/a.md", "- one!\n");
    let (agent, other) = (graph.connect_command(), graph.connect_command());
    let began = Instant::now();
    let add = Add { page: window.page("a"), place: None, text: "poison".into(), author: None, sent: None };
    let wish = agent.wish(What::Add(add), Who::Agent, Expects::Nothing);
    graph.ask_for(agent.hello.sender, 1, wish);
    while other.news.recv_timeout(LONG).is_ok() {}
    assert_eq!(graph.close(LONG), Closed::BrokenDown);
    assert!(graph.connect().news.recv().is_err(), "who comes later hears it, too");
    assert!(began.elapsed() < LONG / 4);
}

/// Runs the test `name` alone, in a process with this fault. `true`: this is that process.
fn has_fault(name: &str, fault: &str, word: &str) -> bool {
    if std::env::var(fault).is_ok() {
        return true;
    }
    let mut alone = Command::new(std::env::current_exe().unwrap());
    assert!(alone.args(["--exact", name]).env(fault, word).status().unwrap().success());
    false
}

/// C12: with one click to the end of its page; the kept text goes when the file has it, and comes again with Undo.
#[test]
fn a_kept_text_goes_back() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.asks_for_kept_texts();
    window.goes("one|");
    window.enters();
    window.writes("mine");
    place.waits_for("pages/a.md", "- one\n- mine\n");
    // he has read it, and then takes it away
    place.put("pages/a.md", "- one\n- mine\n- his\n");
    window.waits_for("- one\n- mine\n- his\n");
    window.goes("one|");
    window.settles();
    place.put("pages/a.md", "- one\n- his\n");
    window.waits_for("- one\n- his\n");
    let texts = |w: &Window| w.kept.iter().map(|k| (k.name.clone(), k.text.clone())).collect::<Vec<_>>();
    let mine = [("a".to_owned(), "mine".to_owned())];
    window.until("the kept text", |w| texts(w) == mine);
    let (text, page) = (window.kept[0].id, window.page("a"));
    assert_eq!(window.kept[0].page, Some(page));

    window.wishes(What::OfCore(OfCore::PutBack(PutBack { text })));
    window.waits_for("- one\n- his\n- mine\n");
    window.wishes(What::OfCore(OfCore::PutBack(PutBack { text })));
    window.settles();
    assert_eq!(window.refused, [Reason::NotKept], "it is there once");
    place.waits_for("pages/a.md", "- one\n- his\n- mine\n");
    window.until("that nothing is kept", |w| w.kept.is_empty());

    window.wishes(What::OfCore(OfCore::Undo(LAST)));
    place.waits_for("pages/a.md", "- one\n- his\n");
    window.until("the kept text", |w| texts(w) == mine);
    window.waits_for("- one\n- his\n");
    assert!(window.stands_at("one|"), "as before");
    assert_eq!(graph.close(LONG), Closed::Saved);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.asks_for_kept_texts();
    window.until("the kept text", |w| texts(w) == mine);
    window.forgets(window.kept[0].id);
    window.until("that nothing is kept", |w| w.kept.is_empty());
    assert_eq!(graph.standing().kept_texts, 0);
}

/// A fault of ours over what a page says costs this page only, and no text (T16).
#[test]
fn a_page_that_breaks_tine_costs_no_other() {
    if !has_fault("a_page_that_breaks_tine_costs_no_other", "TINE_TEST_FAULT_OVER", "poison") {
        return;
    }
    let place = Place::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- other\n"), ("pages/c.md", "- poison\n")]);
    let graph = place.open();
    let (mut window, mut beside) = (Window::on(&graph, "a"), Window::on(&graph, "b"));
    let (a, c) = (window.page("a"), window.page("c"));
    let shown = |graph: &Running| graph.standing().read_only.iter().map(|(page, _)| *page).collect::<Vec<_>>();
    assert_eq!(shown(&graph), [c], "its file was read with the fault");
    window.goes("one|");
    window.writes(" poison");
    window.settles();
    let read_only = |w: &Window| w.near.page(1).is_some_and(|p| matches!(p.read_only, Some(ReadOnly::BreaksTine(_))));
    window.until("that it may only be read", read_only);
    assert!(shown(&graph).contains(&a));
    place.waits_for("pages/a.md", "- one poison\n"); // it was accepted
    beside.goes("other|");
    beside.writes("s");
    beside.settles();
    place.waits_for("pages/b.md", "- others\n");
    assert_eq!(graph.standing().kept_texts, 1);
    // the page is a page again when its file is
    place.put("pages/a.md", "- one poison\n- his\n");
    window.waits_for("- one poison\n- his\n");
    assert!(read_only(&window));
    place.put("pages/a.md", "- one\n- his\n");
    window.waits_for("- one\n- his\n");
    window.until("the page", |w| !read_only(w));
    assert_eq!(graph.close(LONG), Closed::Saved);
}

/// A fault of ours over a wish costs this wish only (T16).
#[test]
fn a_wish_that_breaks_tine_is_refused() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    let agent = graph.connect_command();
    let add = |text: &str, page| What::Add(Add { page, place: None, text: text.into(), author: None, sent: None });
    let mut wish = agent.wish(add("- two", window.page("a")), Who::Agent, Expects::Nothing);
    let good = wish.clone();
    wish.given.stamps = Run::new(serde_json::from_str("18446744073709551615").unwrap(), 1); // no writer has such a one
    graph.ask_for(agent.hello.sender, 1, wish);
    let answer = agent.news.recv_timeout(LONG).unwrap();
    assert!(matches!(answer, News::Refused(Refused { reason: Reason::BreaksTine(_), .. })), "{answer:?}");
    graph.ask_for(agent.hello.sender, 2, good);
    window.waits_for("- one\n- two\n");
    place.waits_for("pages/a.md", "- one\n- two\n");
}

/// The window hears at once why, and it is tried again.
#[test]
#[cfg_attr(windows, ignore = "no file can be closed there by a mode")]
fn a_file_that_cannot_be_read() {
    let place = Place::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- two\n")]);
    place.allows("pages/b.md", 0);
    let graph = place.open();
    let connection = graph.connect_command();
    while graph.snapshot().reading {
        std::thread::sleep(Duration::from_millis(5));
    }
    let b = graph.snapshot().pages.iter().find(|p| p.name == "b").unwrap().id;
    graph.listen(connection.hello.sender, vec![b]);
    let next = || loop {
        if let News::Page(page) = connection.news.recv_timeout(LONG).unwrap() {
            break page;
        }
    };
    let first = next();
    let Some(ReadOnly::CannotRead(why)) = first.read_only else { panic!("{first:?}") };
    assert!(first.unread && why.contains("denied"), "{why}");
    assert_eq!(graph.snapshot().not_read, [(b, why)]);
    // nobody has seen what stands there, so nothing is written there either
    let add = Add { page: b, place: None, text: "- three".into(), author: None, sent: None };
    graph.ask_for(connection.hello.sender, 1, connection.wish(What::Add(add), Who::Agent, Expects::Nothing));
    let answer = loop {
        if let News::Refused(refused) = connection.news.recv_timeout(LONG).unwrap() {
            break refused.reason;
        }
    };
    assert!(matches!(answer, Reason::ReadOnly(_, ReadOnly::CannotRead(_))), "{answer:?}");
    place.allows("pages/b.md", 0o600);
    let then = loop {
        let page = next();
        if !page.unread {
            break page;
        }
    };
    assert_eq!((then.page.blocks().next().unwrap().text(), then.read_only), ("two", None));
    assert_eq!(graph.snapshot().not_read, []);
}

/// No page is another then, but answers that said it is missing say so no more.
#[test]
#[cfg_attr(windows, ignore = "no file can be closed there by a mode")]
fn a_file_that_cannot_be_read_and_goes() {
    let place = Place::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- two\n")]);
    place.allows("pages/b.md", 0);
    let graph = place.open();
    let changes = graph.changes();
    while graph.snapshot().reading {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(graph.snapshot().not_read.len(), 1);
    std::thread::sleep(Duration::from_millis(50));
    while changes.try_recv().is_ok() {}
    place.removes("pages/b.md");
    changes.recv_timeout(LONG).unwrap();
    assert_eq!(graph.snapshot().not_read, []);
}

/// Asked at once at the start, before the files have been read: the answer waits for the last of them.
#[test]
fn the_page_of_a_block() {
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let mut files: Vec<(String, String)> = (0..300).map(|n| (format!("pages/{n:03}.md"), "- a\n".into())).collect();
    files.push(("pages/zz.md".into(), format!("- b\n  id:: {id}\n")));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (&path[..], &text[..])).collect();
    let place = Place::new(&files);
    let graph = place.open();
    let window = graph.connect();
    for asked in [&id.to_uppercase(), "none"] {
        graph.page_of_block(window.hello.sender, asked.into());
        let News::BlockIs { id: of, at } = window.news.recv_timeout(LONG).unwrap() else { panic!() };
        assert_eq!(of, asked.into());
        let found = at.map(|(page, block)| {
            let snapshot = graph.snapshot();
            let page = snapshot.pages.get(page).unwrap();
            (page.file.clone().unwrap(), page.row()[page.position(block).unwrap()].text() == "b")
        });
        assert_eq!(found, (asked != "none").then(|| ("pages/zz.md".to_owned(), true)));
    }
}

#[test]
fn a_part_of_a_picture_and_the_graph_goes_on_to_the_next() {
    let place = Place::new(&[("pages/a.md", "- one\n"), ("logseq/a.png", "0123456789")]);
    let graph = place.open();
    let bytes = |graph: &Running, file| graph.part(file, 2, 3).map(|part| part.bytes);
    assert_eq!(bytes(&graph, "logseq/a.png"), Some(b"234".to_vec()));
    assert_eq!(bytes(&graph, "../drawers"), None);
    assert_eq!(bytes(&graph, "/etc/passwd"), None);
    assert_eq!(bytes(&graph, "logseq/b.png"), None);
    assert_eq!(graph.close(LONG), Closed::Saved);
    assert_eq!(bytes(&graph, "logseq/a.png"), None);
    let next = place.open();
    assert_eq!(bytes(&next, "logseq/a.png"), Some(b"234".to_vec()));
    assert_eq!(next.close(LONG), Closed::Saved);
}

/// Listings of the whole folder overlap with notices of single files here. The older of two was told last once, and the page
/// stood there as gone.
#[test]
fn files_that_come_while_all_are_listed() {
    let old: Vec<(String, String)> = (0..2000).map(|i| (format!("pages/old {i}.md"), format!("- old {i}\n"))).collect();
    let old: Vec<(&str, &str)> = old.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let place = Place::new(&old);
    let graph = place.open();
    let window = graph.connect().hello.sender;
    let new: Vec<(String, String)> = (0..300).map(|i| (format!("new {i}"), format!("- new {i}\n"))).collect();
    for (name, text) in &new {
        place.put(&format!("pages/{name}.md"), text);
        graph.in_front(window, true);
        std::thread::sleep(Duration::from_millis(4));
    }
    let until = Instant::now() + LONG;
    loop {
        let snapshot = graph.snapshot();
        let text = |name: &String| snapshot.pages.iter().find(|p| p.name == *name).and_then(|p| graph.text_of(p.id));
        let missing: Vec<_> = new.iter().filter(|(name, said)| text(name).as_ref() != Some(said)).collect();
        if missing.is_empty() {
            break;
        }
        assert!(Instant::now() < until, "{} of {}, such as {:?}", missing.len(), new.len(), missing[0]);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(graph.close(LONG), Closed::Saved);
}

#[test]
fn typing_and_saving_finish_while_a_device_report_is_still_reading() {
    let place = Place::new(&[("pages/a.md", "- one\n"), ("movie", &"x".repeat(4 << 20))]);
    let graph = place.open();
    let mut window = Window::on(&graph, "a");
    window.goes("one|");
    let (ready, paused) = std::sync::mpsc::channel();
    let (resume, next) = std::sync::mpsc::channel();
    let reader = graph.clone();
    let scan = std::thread::spawn(move || {
        let calls = std::cell::Cell::new(0);
        reader.inventory(&|| {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                ready.send(()).unwrap();
                next.recv_timeout(LONG).unwrap();
            }
            false
        })
    });
    paused.recv_timeout(LONG).unwrap();
    window.writes(" more");
    window.settles();
    place.waits_for("pages/a.md", "- one more\n");
    assert!(window.stands_at("one more|"));
    resume.send(()).unwrap();
    assert!(!scan.join().unwrap().unwrap().stable);
    assert_eq!(graph.close(LONG), Closed::Saved);
}
