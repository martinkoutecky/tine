//! Sections that are one block with what is under it: W3, W5, W11.
mod small;
use acts::*;
use near::Caret;
use rules::{BlockId, Place};
use small::*;

const NOTES: &str = "- above\n- R\n\t- b\n\t\t- c\n\t- d\n- below\n";

/// A window with the section of `R` and the whole page beside it, and another with the page.
fn windows(source: &str, at: &str) -> (Core, Screen, Screen) {
    let core = Core::of(&[source, "- o\n"]);
    let (mut me, you) = (Screen::of_block(&core, ME, PAGE, "R", &[PAGE]), Screen::of(&core, YOU, &[PAGE, OTHER]));
    if !at.is_empty() {
        me.goes(Some(me.at(at)));
    }
    (core, me, you)
}
fn arrives(core: &mut Core, from: &mut Screen, other: &mut Screen) {
    for news in from.sends(core) {
        from.hear(news.clone());
        other.hear(news);
    }
}
fn blocks(screen: &Screen, texts: &[&str]) -> Vec<BlockId> {
    texts.iter().map(|t| screen.block(t)).collect()
}

#[test]
fn one_block_with_what_is_under_it() {
    let (mut core, mut me, mut you) = windows(NOTES, "b|");
    assert_eq!(me.shows(), "- R\n\t- b|\n\t\t- c\n\t- d\n");
    assert_eq!(me.shows_in(2), "- above\n- R\n\t- b\n\t\t- c\n\t- d\n- below\n");
    me.writes("1");
    assert_eq!(me.shows(), "- R\n\t- b1|\n\t\t- c\n\t- d\n");
    assert!(me.shows_in(2).contains("- b1\n"));
    you.goes(Some(you.at("above|")));
    you.enters();
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- R\n\t- b1|\n\t\t- c\n\t- d\n", "what comes outside is not seen");
    arrives(&mut core, &mut me, &mut you);
    assert!(you.shows().contains("\t- b1\n"));
}

/// The acts stay in it, here and in the core alike (C15); on the whole page beside it the same blocks go on.
#[test]
fn nothing_leads_out() {
    let (mut core, mut me, mut you) = windows(NOTES, "d|");
    let outdent = |s: &Screen| What::Outdent(Outdent { page: PAGE, blocks: blocks(s, &["d"]) });
    me.wishes(outdent(&me));
    assert_eq!(me.last.refused, [Reason::CannotGoThere]);
    let there = Caret { section: 2, ..me.caret.unwrap() };
    me.goes(Some(there));
    me.wishes(outdent(&me));
    assert_eq!(me.last.refused, []);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n");
    assert_eq!(me.shows_in(2), "- above\n- R\n\t- b\n\t\t- c\n- d|\n- below\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(you.shows(), "- above\n- R\n\t- b\n\t\t- c\n- d\n- below\n");
}

#[test]
fn enter_in_the_root_makes_a_child() {
    let mut core = Core::of(&["- R\n\t- b\n- z\n"]);
    let mut me = Screen::of_block(&core, ME, PAGE, "R", &[]);
    let mut you = Screen::of(&core, YOU, &[PAGE]);
    let block = you.block("R");
    you.wishes(What::Fold(Fold::one(PAGE, block, true)));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!((me.shows().as_str(), you.shows().as_str()), ("- R\n\t- b\n", "+ R\n- z\n"), "the root is always open");
    me.goes(Some(me.at("R|")));
    me.enters();
    me.writes("n");
    assert_eq!(me.shows(), "- R\n\t- n|\n\t- b\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.visible(PAGE), "R\nn\nb\nz\n");
}

/// The cursor of the row that has left the root stays until it is moved.
#[test]
fn the_row_of_the_cursor_stays_when_it_goes_out() {
    let (mut core, mut me, mut you) = windows(NOTES, "d|");
    you.wishes(What::Outdent(Outdent { page: PAGE, blocks: blocks(&you, &["d"]) }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n\tx d|\n");
    me.writes("!");
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n\tx d!|\n");
    me.goes(None);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n");
    arrives(&mut core, &mut me, &mut you);
    assert!(core.text(PAGE).contains("d!\n"));
}

/// To a page that is not held here, and back again.
#[test]
fn a_root_that_goes_to_another_page_takes_the_section_along() {
    let (mut core, mut me, mut you) = windows(NOTES, "b|");
    let to = |page, after| Place { page, under: None, after };
    you.wishes(What::Move(Move { page: PAGE, blocks: blocks(&you, &["R"]), to: to(OTHER, None) }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- R\n\t- b|\n\t\t- c\n\t- d\n", "until the page is here");
    assert!(me.near.pages().contains(&OTHER));
    me.hear(core.page(OTHER));
    assert_eq!(me.near.page(1).unwrap().page, OTHER);
    me.writes("1");
    assert_eq!(me.shows(), "- R\n\t- b1|\n\t\t- c\n\t- d\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(OTHER), "R\n\tb1\n\t\tc\n\td\no\n");
    let block = me.block("R");
    you.wishes(What::Move(Move { page: OTHER, blocks: vec![block], to: to(PAGE, None) }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.near.page(1).unwrap().page, PAGE);
    assert_eq!(me.shows(), "- R\n\t- b1|\n\t\t- c\n\t- d\n");
}

#[test]
fn a_root_that_is_removed() {
    let (mut core, mut me, mut you) = windows(NOTES, "b|");
    let all = blocks(&me, &["R", "b", "c", "d"]);
    you.wishes(What::Delete(Delete { page: PAGE, blocks: you.near.seen(1, &all), unseen: false }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "\tx b|\n");
    assert!(me.near.page(1).unwrap().root_is_gone);
    me.goes(None);
    assert_eq!(me.shows(), "");
}

/// With no cursor anywhere, an act leaves it in the first section that can show it, not in the first of that page.
#[test]
fn the_cursor_goes_where_it_can_be_seen() {
    let (_, mut me, _) = windows(NOTES, "");
    let above = Caret { section: 2, block: me.near.rows(2)[0].block, at: 5 };
    let spot = me.near.spot(above).unwrap();
    me.wishes(What::Enter(Enter { spot }));
    assert_eq!(me.shows_in(2), "- above\n- |\n- R\n\t- b\n\t\t- c\n\t- d\n- below\n");
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n\t- d\n");
}

#[test]
fn folds_for_looking() {
    let (mut core, mut me, mut you) = windows(NOTES, "");
    let b = me.block("b");
    let shown = me.near.fold_here(1, &[b], &[], now()).shown;
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t+ b\n\t- d\n");
    assert!(me.shows_in(2).contains("\t\t- c\n"), "only there");
    assert_eq!((me.near.unanswered().len(), me.near.page(1).unwrap().page), (0, PAGE), "nobody else hears of it");
    // the cursor's row is open all the same
    you.wishes(What::Fold(Fold::one(PAGE, b, true)));
    arrives(&mut core, &mut you, &mut me);
    let shown = me.near.fold_here(1, &[], &[b], now()).shown;
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n\t- d\n");
    assert!(me.shows_in(2).contains("\t+ b\n"));
}

/// Folded only here the row closes at once: the cursor, which was under it, goes to its end, as after a fold that all see.
#[test]
fn a_fold_for_looking_takes_the_cursor_out() {
    let (_, mut me, _) = windows(NOTES, "c|");
    let done = me.near.fold_here(1, &[me.block("b")], &[], now());
    me.draw(done.shown);
    assert_eq!(me.shows(), "- R\n\t+ b|\n\t- d\n");
}

/// As many levels as the user has set, whatever the page has folded; what comes later is as it says itself.
#[test]
fn so_many_levels_are_open() {
    let source = "- above\n- R\n\t- b\n\t  collapsed:: true\n\t\t- c\n\t\t\t- e\n\t- d\n- below\n";
    let core = Core::of(&[source]);
    let mut me = Screen::of(&core, ME, &[]);
    let block = core.pages.get(PAGE).unwrap().blocks().find(|b| b.text() == "R").unwrap().id;
    let section = me.near.show_block(PAGE, block);
    me.rows.insert(section, vec![]);
    let shown = me.near.open_levels(section, Some(2));
    me.draw(shown);
    assert_eq!(me.shows(), "", "its page is on its way");
    me.hear(core.page(PAGE));
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t+ c\n\t- d\n");
    let shown = me.near.open_levels(section, Some(1));
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t+ b\n\t- d\n");
    let shown = me.near.fold_here(section, &[], &[me.block("b")], now()).shown;
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t+ c\n\t- d\n", "that one alone");
    let shown = me.near.open_levels(section, Some(u16::MAX));
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t- b\n\t\t- c\n\t\t\t- e\n\t- d\n");
    let shown = me.near.open_levels(section, None);
    me.draw(shown);
    assert_eq!(me.shows(), "- R\n\t+ b\n\t- d\n", "as the page has it");
    me.goes(Some(me.at("d|")));
    let shown = me.near.open_levels(section, Some(1));
    me.draw(shown);
    me.enters();
    me.wishes(What::Indent(Indent { page: PAGE, blocks: vec![me.near.rows(section)[3].block] }));
    me.writes("new");
    me.goes(None);
    assert_eq!(me.shows(), "- R\n\t+ b\n\t- d\n\t\t- new\n", "what one writes is not folded away");
}

/// A parent is opened in place: more is seen around, and the cursor stays in its row.
#[test]
fn a_parent_opened_in_place() {
    let core =
        Core::of(&["- above\n- a\n\t- p\n\t  collapsed:: true\n\t\t- R\n\t\t\t- b\n\t\t- q\n\t\t\t- r\n- below\n"]);
    let mut me = Screen::of_block(&core, ME, PAGE, "R", &[]);
    let of =
        |text: &str| core.pages.get(PAGE).unwrap().blocks().find(|b| b.text().lines().next() == Some(text)).unwrap().id;
    let shown = me.near.open_levels(1, Some(1));
    me.draw(shown);
    me.goes(Some(me.at("b|")));
    assert_eq!(me.shows(), "- R\n\t- b|\n");
    let shown = me.near.widen(1, of("a"));
    me.draw(shown);
    assert_eq!(me.shows(), "- a\n\t- p\n\t\t- R\n\t\t\t- b|\n\t\t- q\n\t\t\t- r\n");
    me.writes("!");
    assert!(me.shows().contains("- b!|\n"));
}

/// The head of a page alone.
#[test]
fn the_head_of_a_page() {
    let core = Core::of(&["tags:: x\n\n- a\n\t- b\n"]);
    let mut me = Screen::of(&core, ME, &[]);
    let head = core.pages.get(PAGE).unwrap().row()[0].id;
    let section = me.near.show_block(PAGE, head);
    me.rows.insert(section, vec![]);
    me.hear(core.page(PAGE));
    assert_eq!(me.shows(), "= tags:: x\n");
}

/// The id in the file decides, before place and words: blocks with the same words have changed places meanwhile.
#[test]
fn a_root_that_is_known_by_its_id() {
    let core = Core::of(&["- b\n  id:: one\n\t- c\n- b\n  id:: two\n\t- d\n"]);
    let me = Screen::of(&core, ME, &[PAGE]);
    let c = &me.near.way(1, Some(me.block("c")))[0];
    let found = |notes: &str| {
        let core = Core::of(&[notes]);
        let mut near = near::Near::new(core.hello(ME));
        let section = near.show_sought(PAGE, c.nth, c.print, c.id.clone());
        near.hear(core.page(PAGE));
        near.rows(section).last().map(|r| r.text.clone())
    };
    assert_eq!(found("- b\n  id:: two\n\t- d\n- b\n  id:: one\n\t- c\n").as_deref(), Some("c"));
    assert_eq!(found("- x\n- other words\n  id:: one\n\t- c\n").as_deref(), Some("c"));
    assert_eq!(found("- b\n  id:: two\n\t- d\n"), None, "never the other one");
    assert_eq!(found("- b\n\t- c\n").as_deref(), Some("c"), "somebody took the line away");
}

/// After a restart a block has another stamp: it is found by its place and its words, and another one never stands for it
/// (17, H5).
#[test]
fn a_root_that_is_known_by_its_words() {
    let way = |notes: &str, at: &str| {
        let core = Core::of(&[notes]);
        let me = Screen::of(&core, ME, &[PAGE]);
        me.near.way(1, Some(me.block(at)))
    };
    let steps = way(NOTES, "c");
    let said: Vec<_> = steps.iter().map(|s| (s.words.as_str(), s.nth)).collect();
    assert_eq!(said, [("R", 1), ("b", 2), ("c", 3)]);
    let b = &steps[1];
    let found = |notes: &str| {
        let mut near = near::Near::new(Core::of(&[notes]).hello(ME));
        let section = near.show_sought(PAGE, b.nth, b.print, b.id.clone());
        assert!(!near.page(section).unwrap().root_is_gone, "the page is on its way");
        near.hear(Core::of(&[notes]).page(PAGE));
        let texts: Vec<_> = near.rows(section).into_iter().map(|r| r.text).collect();
        (texts.join(" "), near.page(section).unwrap().root_is_gone)
    };
    assert_eq!(found(NOTES), ("b c".into(), false));
    assert_eq!(found("- new\n- R\n\t- x\n\t- b\n\t\t- c\n"), ("b c".into(), false), "elsewhere, but the only one");
    assert_eq!(found("- b\n- R\n\t- b\n\t\t- c\n"), ("b c".into(), false), "of two the one that stands there");
    assert_eq!(found("- b\n- R\n\t- x\n\t- b\n"), (String::new(), true), "neither stands there");
    assert_eq!(found("- R\n\t- bee\n"), (String::new(), true));
}

/// Today is the newest page of the journal and has the greatest number, and is to come before the days under it.
#[test]
fn what_was_shown_first_is_asked_for_first() {
    let mut near = near::Near::new(Core::of(&["- a\n", "- b\n"]).hello(ME));
    near.show(OTHER);
    near.show(PAGE);
    near.show(OTHER);
    assert_eq!(near.pages(), [OTHER, PAGE]);
}

#[test]
fn seen_in_the_order_asked_with_each_descendant_once() {
    let (_, me, _) = windows(NOTES, "");
    let [b, c, d] = [me.block("b"), me.block("c"), me.block("d")];
    let seen = |asked: &[BlockId]| me.near.seen(1, asked).into_iter().map(|s| s.block).collect::<Vec<_>>();
    assert_eq!(seen(&[b]), [b, c]);
    assert_eq!(seen(&[d, b, d, c]), [d, b, c]);
}
