//! One window and what comes from elsewhere: W1 to W7.
mod small;
use acts::*;
use near::{Caret, Submission};
use page::{ReadOnly, State};
use rules::{Change, Edit, Letters};
use small::*;

/// A core with one page, a window that shows it with the cursor at a place, and another window.
fn windows(source: &str, at: &str) -> (Core, Screen, Screen) {
    let core = Core::of(&[source]);
    let (mut me, you) = (Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE]));
    if !at.is_empty() {
        me.goes(Some(me.at(at)));
    }
    (core, me, you)
}

/// What one has done comes to both.
fn arrives(core: &mut Core, from: &mut Screen, other: &mut Screen) {
    for news in from.sends(core) {
        from.hear(news.clone());
        other.hear(news);
    }
}

/// The places of marks are counted in steps, with letters of all lengths going over their edges.
#[test]
fn marks_far_into_a_long_text() {
    let word = |i: usize| format!("{}**{i}**", ["a", "é", "本", "𝒳"][i % 4].repeat(i % 7));
    let text: String = (0..2000).map(word).collect();
    let (_, me, _) = windows(&format!("- {text}\n"), "");
    let units: Vec<u16> = text.encode_utf16().collect();
    let marks = me.near.marks(1, me.block(&text));
    let bold = marks
        .iter()
        .map(|m| String::from_utf16(&units[m.from..m.to]).unwrap())
        .filter(|w| w.starts_with("**") && w.len() > 2);
    assert_eq!(bold.collect::<Vec<_>>(), (0..2000).map(|i| format!("**{i}**")).collect::<Vec<_>>());
}

#[test]
fn letters_and_enter() {
    let (mut core, mut me, mut you) = windows("- ab\n- cd\n", "ab|");
    me.writes("x");
    assert!(me.last.rows.is_empty(), "what the screen has is not drawn again");
    me.enters();
    assert_eq!(me.shows(), "- abx\n- |\n- cd\n");
    me.writes("né");
    me.writes("w");
    assert_eq!(me.shows(), "- abx\n- néw|\n- cd\n");
    you.goes(Some(you.at("c|d")));
    you.writes("Y");
    let theirs = you.sends(&mut core);
    theirs.iter().for_each(|n| me.hear(n.clone()));
    assert_eq!(me.shows(), "- abx\n- néw|\n- cYd\n");
    arrives(&mut core, &mut me, &mut you);
    theirs.into_iter().for_each(|n| you.hear(n));
    assert_eq!(you.shows(), "- abx\n- néw\n- cY|d\n");
    assert_eq!(core.text(PAGE), "abx\nnéw\ncYd\n");
    assert!(me.near.unanswered().is_empty());
}

#[test]
fn places_are_counted_as_the_screen_does() {
    let (mut core, mut me, mut you) = windows("- 𝒳é日z\n", "𝒳é|日z");
    assert_eq!(me.caret.unwrap().at, 3);
    me.writes("𝒴");
    let at = me.at("𝒳é𝒴|日z");
    me.types(at, at.at + 1, "本");
    assert_eq!(me.shows(), "- 𝒳é𝒴本|z\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "𝒳é𝒴本z\n");
    assert_eq!(me.near.marks(1, me.block("𝒳é𝒴本z")), vec![]);
}

#[test]
fn hidden_lines_are_counted_in() {
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let source = format!("- **a**\n  id:: {id}\n  bc\n-\n  id:: {}\n", id.replace('6', "7"));
    let (mut core, mut me, mut you) = windows(&source, "**a**/|bc".replace('/', "\n").as_str());
    me.writes("x");
    assert_eq!(me.shows(), "- **a**/x|bc\n- \n");
    assert_eq!(me.near.marks(1, me.block("**a**\nxbc")).iter().map(|m| m.to).max(), Some(5));
    // Backspace over the end of the hidden line
    me.types(me.at("**a**|\nxbc"), 6, "");
    assert_eq!(me.shows(), "- **a**|xbc\n- \n");
    me.goes(Some(me.at("|")));
    me.writes("n");
    me.writes("m");
    assert_eq!(me.shows(), "- **a**xbc\n- nm|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(you.shows(), "- **a**xbc\n- nm\n");
    let text = core.text(PAGE);
    assert!(text.starts_with(&format!("**a**xbc/id:: {id}\nnm/id:: ")), "{text}");
}

#[test]
fn a_block_that_says_only_its_id() {
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let (mut core, mut me, mut you) = windows(&format!("- id:: {id}\n"), "|");
    me.writes("n");
    me.writes("m");
    assert_eq!(me.shows(), "- nm|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), format!("nm/id:: {id}\n"));
}

#[test]
fn a_block_that_gets_an_id_is_drawn_with_it() {
    let (mut core, mut me, mut you) = windows("- ab\n- cd\n", "ab|");
    let block = me.caret.unwrap().block;
    me.wishes(What::GiveId(GiveId { page: PAGE, ids: vec![(block, "a-1".into())] }));
    let id = |screen: &Screen| screen.rows[&1].iter().find(|r| r.block == block).unwrap().id.clone();
    assert_eq!(id(&me), Some("a-1".into()));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(id(&you), Some("a-1".into()));
}

#[test]
fn an_empty_page_has_a_row_to_write_in() {
    let (mut core, mut me, mut you) = windows("", "|");
    you.goes(Some(you.at("|")));
    assert_eq!(me.shows(), "? |\n");
    me.writes("a");
    assert_eq!(me.shows(), "- a|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(you.shows(), "- a\n? |\n", "the row with the cursor stays, under what comes");
    you.writes("b");
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- a|\n- b\n");
    me.goes(None);
    for text in ["a", "b"] {
        let blocks = me.near.seen(1, &[me.block(text)]);
        me.wishes(What::Delete(Delete { page: PAGE, blocks, unseen: false }));
    }
    assert_eq!(me.shows(), "? |\n");
    me.writes("c");
    assert_eq!(me.shows(), "- c|\n", "not the removed one with its letters");
}

#[test]
fn letters_typed_before_the_page_is_there() {
    let core = Core::of(&["- old\n"]);
    let mut me = Screen::of(&core, ME, &[]);
    let section = me.near.show(PAGE);
    me.rows.insert(section, vec![]);
    let bare = rules::Page::new(PAGE, "p1".into(), page::Kind::Markdown, rules::BlockId(rules::Stamp::new(0, 9)));
    me.hear(News::Page(PageNews { revision: 0, page: bare.into(), read_only: None, unread: true }));
    assert!(me.near.page(1).unwrap().waiting);
    me.goes(Some(me.at("|")));
    me.writes("new");
    me.hear(core.page(PAGE));
    assert_eq!(me.shows(), "- old\n- new|\n");
    assert!(!me.near.page(1).unwrap().waiting);
}

/// He has left the page and come back at once; before it comes whole, another's wish on it is answered, which holds it too.
#[test]
fn what_another_did_comes_before_the_page() {
    let core = Core::of(&["- old\n"]);
    let mut me = Screen::of(&core, ME, &[]);
    let section = me.near.show(PAGE);
    me.rows.insert(section, vec![]);
    let News::Page(PageNews { page, .. }) = core.page(PAGE) else { unreachable!() };
    me.hear(News::Accepted(Accepted {
        revision: 1,
        answers: Answers::Nobody,
        from: Who::Program,
        because_of: None,
        edit: rules::Edit::default(),
        whole: vec![page],
        cursor: Cursor::Stays,
        told: vec![],
    }));
    assert!(me.near.page(1).unwrap().waiting);
    me.hear(core.page(PAGE));
    assert_eq!(me.shows(), "- old\n");
}

#[test]
fn the_row_of_the_cursor_stays() {
    // folded elsewhere, it is drawn open
    let (mut core, mut me, mut you) = windows("- a\n\t- b\n\t\t- c\n- d\n", "c|");
    you.wishes(What::Fold(Fold::one(PAGE, you.block("a"), true)));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!((me.shows().as_str(), you.shows().as_str()), ("- a\n\t- b\n\t\t- c|\n- d\n", "+ a\n- d\n"));
    me.goes(Some(me.at("d|")));
    assert_eq!(me.shows(), "+ a\n- d|\n");
    // removed elsewhere, it is marked, and a letter wakes it
    let blocks = you.near.seen(1, &[you.block("d")]);
    you.wishes(What::Delete(Delete { page: PAGE, blocks, unseen: false }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!((me.shows().as_str(), you.shows().as_str()), ("+ a\nx d|\n", "+ a\n"));
    me.writes("!");
    assert_eq!(me.shows(), "+ a\n- d!|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(you.shows(), "+ a\n- d!\n");
}

#[test]
fn a_fold_of_ones_own_closes_the_row() {
    let (_, mut me, _) = windows("- a\n\t- b\n- d\n", "b|");
    let block = me.block("a");
    me.wishes(What::Fold(Fold::one(PAGE, block, true)));
    assert_eq!(me.shows(), "+ a|\n- d\n");
}

#[test]
fn a_block_in_folds_is_come_to() {
    let (mut core, mut me, mut you) = windows("- a\n\t- b\n\t\t- c\n- d\n", "d|");
    let (a, b, c) = (me.block("a"), me.block("b"), me.block("c"));
    for block in [b, a] {
        you.wishes(What::Fold(Fold::one(PAGE, block, true)));
    }
    arrives(&mut core, &mut you, &mut me);
    assert_eq!((me.shows().as_str(), me.near.row_for(1, c)), ("+ a\n- d|\n", Some(a)));
    let before = core.text(PAGE);
    me.comes_to(c);
    assert_eq!((me.shows().as_str(), me.near.row_for(1, c)), ("- a\n\t- b\n\t\t- |c\n- d\n", Some(c)));
    me.goes(Some(me.at("d|")));
    assert_eq!(me.shows(), "+ a\n- d|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), before);
    you.wishes(What::Delete(acts::Delete { page: PAGE, blocks: you.near.seen(1, &[a]), unseen: false }));
    arrives(&mut core, &mut you, &mut me);
    me.comes_to(c);
    assert_eq!((me.shows().as_str(), me.near.row_for(1, c)), ("- d|\n", None));
}

#[test]
fn a_block_that_goes_to_a_page_not_held() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let mut you = Screen::of(&core, YOU, &[PAGE, OTHER]);
    me.goes(Some(me.at("a|")));
    let to = rules::Place { page: OTHER, under: None, after: None };
    you.wishes(What::Move(Move { page: PAGE, blocks: vec![you.block("a")], to }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "x a|\n- b\n");
    me.writes("1");
    me.writes("2");
    assert_eq!(me.shows(), "x a12|\n- b\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(OTHER), "a12\no\n");
    me.goes(None);
    assert_eq!(me.shows(), "- b\n");
}

/// Its row stays in the old place until the cursor leaves it, and both rows read as the block does.
#[test]
fn a_block_that_goes_to_another_page_on_the_screen() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
    let mut you = Screen::of(&core, YOU, &[PAGE, OTHER]);
    let block = me.block("a");
    me.goes(Some(me.at("a|")));
    let to = rules::Place { page: OTHER, under: None, after: None };
    you.wishes(What::Move(Move { page: PAGE, blocks: vec![block], to }));
    arrives(&mut core, &mut you, &mut me);
    you.goes(Some(Caret { section: 2, block, at: 1 }));
    you.writes("Y");
    arrives(&mut core, &mut you, &mut me);
    let there = |me: &Screen| me.near.rows(2)[0].text.clone();
    assert_eq!((me.shows(), there(&me)), ("x a|Y\n- b\n".into(), "aY".into()));
    me.writes("1");
    me.writes("2");
    assert_eq!((me.shows(), there(&me)), ("x a12|Y\n- b\n".into(), "a12Y".into()));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(OTHER), "a12Y\no\n");
}

/// T17: keys wait for an act over two files, but not longer than until the core says that it waits itself.
#[test]
fn keys_go_on_beside_an_act_that_waits() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
    let mut you = Screen::of(&core, YOU, &[PAGE]);
    me.goes(Some(me.at("b|")));
    let to = rules::Place { page: OTHER, under: None, after: None };
    me.wishes(What::Move(Move { page: PAGE, blocks: vec![me.block("a")], to }));
    assert_eq!((me.shows(), me.last.waits), ("- a\n- b|\n".into(), true), "it is not done ahead");
    let answers = Answers::Wish { sender: ME, number: me.out[0].number };
    me.hear(News::Waits(Waits { answers, on: WaitsFor::Page(OTHER) }));
    assert!(!me.last.waits);
    let there = |me: &Screen| me.near.waiting().into_iter().map(|w| (w.pages, w.stopped_by)).collect::<Vec<_>>();
    assert_eq!(there(&me), [(vec!["p1".to_owned(), "p2".to_owned()], Some("p2".to_owned()))]);
    me.writes("1");
    assert_eq!(me.shows(), "- a\n- b1|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!((me.shows(), core.text(OTHER)), ("- b1|\n".into(), "a\no\n".into()));
    assert!(me.near.waiting().is_empty());
}

/// T17: no key waits for a file. When its link comes, the cursor goes behind it, but only if it stands where it stood.
#[test]
fn keys_go_on_beside_a_file_on_its_way() {
    for (writes, after) in [("", "- a ![](../assets/x.png)|\n"), ("1", "- a ![](../assets/x.png)1|\n")] {
        let mut core = Core::of(&["- a\n"]);
        let mut me = Screen::of(&core, ME, &[PAGE]);
        me.goes(Some(me.at("a|")));
        let at = PasteAt::Spot(me.near.spot(me.at("a|")).unwrap());
        let files = vec![Attached { number: 1, name: "x.png".into(), file: None }];
        me.wishes(What::Attach(Attach { at, instead_of: None, files }));
        assert!(!me.last.waits);
        let mut wish = me.out.remove(0);
        me.hear(News::Waits(Waits { answers: Answers::Wish { sender: ME, number: wish.number }, on: WaitsFor::File }));
        if !writes.is_empty() {
            me.writes(writes);
            me.sends(&mut core).into_iter().for_each(|news| me.hear(news));
        }
        let What::Attach(attach) = &mut wish.wish.what else { unreachable!() };
        attach.files[0].file = Some("assets/x.png".into());
        let accepted = core.take(ME, &wish);
        me.hear(accepted);
        assert_eq!(me.shows(), after);
    }
}

/// T17: nor for a plugin. What is typed behind the press stands at once, and the cursor stays where the hand is.
#[test]
fn keys_go_on_beside_a_press_that_waits() {
    let (_, mut me, _) = windows("- a\n", "a|");
    me.wishes(What::OfCore(OfCore::Press(Press {
        plugin: Sender { log: 1, count: 9 },
        command: "done".into(),
        page: Some(PAGE),
        block: None,
    })));
    assert!(!me.last.waits);
    me.writes("1");
    assert_eq!(me.shows(), "- a1|\n");
    let answers = Answers::Wish { sender: ME, number: 1 };
    me.hear(News::Waits(Waits { answers, on: WaitsFor::Plugin }));
    me.writes("2");
    let (edit, cursor) = (rules::Edit(vec![]), Cursor::Stays);
    let (from, because_of, whole, told) = (Who::Me, None, vec![], vec![]);
    me.hear(News::Accepted(Accepted { revision: 1, answers, from, because_of, edit, whole, cursor, told }));
    assert_eq!(me.shows(), "- a12|\n");
    assert!(me.near.waiting().is_empty());
}

/// T17: the core has the link, and what is done here before the window hears of it was meant for behind the link.
#[test]
fn what_is_done_before_a_link_is_heard_of_stands_behind_it() {
    type Does = fn(&mut Screen);
    let cases: [(&str, &str, Does, &str); 6] = [
        ("- a\n", "a|", |me| me.writes("1"), "- a ![](../assets/1.png)1|\n"),
        ("- ab\n", "a|b", |me| me.writes("1"), "- a ![](../assets/1.png)1|b\n"),
        ("-\n", "|", |me| me.writes("1"), "- ![](../assets/1.png)1|\n"),
        ("- a\n", "a|", Screen::enters, "- a ![](../assets/1.png)\n- |\n"),
        ("- ab\n", "a|b", Screen::enters, "- a ![](../assets/1.png)\n- |b\n"),
        (
            "- a\n",
            "a|",
            |me| {
                me.writes("1");
                me.writes("2");
                me.enters();
                me.writes("3")
            },
            "- a ![](../assets/1.png)12\n- 3|\n",
        ),
    ];
    for (source, at, does, after) in cases {
        let (mut core, mut me, mut you) = windows(source, at);
        let link = core.take(ME, &brought(&mut me, 1));
        does(&mut me);
        me.hear(link.clone());
        you.hear(link);
        assert_eq!(me.shows(), after);
        arrives(&mut core, &mut me, &mut you);
        assert_eq!((me.shows(), you.shows()), (after.into(), after.replace('|', "")));
    }
}

/// Two pasted one right after the other, and a letter: they stand in that order, whichever file is there first, and
/// whatever this window has heard when it is typed.
#[test]
fn two_files_on_their_way_and_a_letter() {
    let after = "- a ![](../assets/1.png) ![](../assets/2.png)x|\n";
    for second_comes_first in [false, true] {
        for heard in 0..3 {
            let (mut core, mut me, mut you) = windows("- a\n", "a|");
            let mut files = [brought(&mut me, 1), brought(&mut me, 2)];
            if second_comes_first {
                files.reverse();
            }
            let mut news: Vec<News> = files.iter().map(|wish| core.take(ME, wish)).collect();
            for one in news.drain(..heard) {
                me.hear(one);
            }
            me.writes("x");
            news.into_iter().for_each(|one| me.hear(one));
            arrives(&mut core, &mut me, &mut you);
            assert_eq!(me.shows().replace(' ', ""), after.replace(' ', ""), "{second_comes_first} {heard}");
        }
    }
}

/// A file is pasted at the cursor; the wish as it is when the file is there.
fn brought(me: &mut Screen, number: u64) -> Submission {
    let at = PasteAt::Spot(me.near.spot(me.caret.unwrap()).unwrap());
    let files = vec![Attached { number, name: format!("{number}.png"), file: None }];
    me.wishes(What::Attach(Attach { at, instead_of: None, files }));
    let mut wish = me.out.pop().unwrap();
    me.hear(News::Waits(Waits { answers: Answers::Wish { sender: ME, number: wish.number }, on: WaitsFor::File }));
    let What::Attach(attach) = &mut wish.wish.what else { unreachable!() };
    attach.files[0].file = Some(format!("assets/{number}.png"));
    wish
}

/// Its letters stand on the other page then, and the row under the cursor has none (W2: the cursor counts).
#[test]
fn a_row_joined_to_a_block_on_another_page() {
    for enters in [false, true] {
        let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
        let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
        let mut you = Screen::of(&core, YOU, &[PAGE, OTHER]);
        let (a, b) = (me.block("a"), me.block("b"));
        let to = rules::Place { page: OTHER, under: None, after: None };
        me.wishes(What::Move(Move { page: PAGE, blocks: vec![a], to }));
        arrives(&mut core, &mut me, &mut you);
        me.goes(Some(me.at("b|")));
        me.writes("1");
        me.writes("2");
        arrives(&mut core, &mut me, &mut you);
        you.wishes(What::Join(Join { page: PAGE, upper: Some(a), lower: b }));
        arrives(&mut core, &mut you, &mut me);
        if enters {
            me.enters();
        }
        me.writes("3");
        me.writes("4");
        arrives(&mut core, &mut me, &mut you);
        let wanted = if enters { "ab12\n34\no\n" } else { "ab1234\no\n" };
        assert_eq!((core.text(PAGE), core.text(OTHER)), ("".into(), wanted.into()));
    }
}

/// The core has heard first that the row was joined to another, and then does not move it.
#[test]
fn letters_in_a_row_that_was_moved_here_only() {
    let mut core = Core::of(&["- a\n- b\n- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let mut you = Screen::of(&core, YOU, &[PAGE]);
    let (a, b) = (you.block("a"), you.block("b"));
    you.wishes(What::Join(Join { page: PAGE, upper: Some(a), lower: b }));
    let joined = you.sends(&mut core);
    let to = rules::Place { page: PAGE, under: None, after: Some(me.block("o")) };
    me.wishes(What::Move(Move { page: PAGE, blocks: vec![b], to }));
    me.goes(Some(Caret { section: 1, block: b, at: 1 }));
    me.writes("1");
    joined.into_iter().for_each(|news| me.hear(news));
    me.writes("2");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "ab12\no\n");
}

/// The same with Enter, and with letters in the row that it has made.
#[test]
fn enter_in_a_row_that_was_moved_here_only() {
    let mut core = Core::of(&["- a\n- b\n- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let mut you = Screen::of(&core, YOU, &[PAGE]);
    let (a, b) = (you.block("a"), you.block("b"));
    you.wishes(What::Join(Join { page: PAGE, upper: Some(a), lower: b }));
    let joined = you.sends(&mut core);
    let to = rules::Place { page: PAGE, under: None, after: Some(me.block("o")) };
    me.wishes(What::Move(Move { page: PAGE, blocks: vec![b], to }));
    me.goes(Some(Caret { section: 1, block: b, at: 1 }));
    me.enters();
    me.writes("1");
    me.writes("2");
    joined.into_iter().for_each(|news| me.hear(news));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "ab\n12\no\n");
}

/// Enter in an empty row at the end moves it out, and makes none. So it seems here for a moment; but in the core somebody
/// has written in the row by then, and Enter does make one.
#[test]
fn letters_in_a_row_that_was_made_here_only() {
    let mut core = Core::of(&["- a\n\t- b\n"]);
    let (mut me, mut you) = (Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE]));
    me.goes(Some(me.at("b|")));
    me.enters();
    me.writes("1");
    let at = you.at("|b");
    you.goes(Some(at));
    you.types(at, 1, "");
    you.writes("x");
    let mut news = you.sends(&mut core).into_iter();
    me.hear(news.next().unwrap());
    assert_eq!(me.shows(), "- a\n- 1|\n");
    me.writes("2");
    news.for_each(|n| me.hear(n));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(me.shows(), "- a\n\t- x\n\t- 12|\n");
}

/// The property goes behind the letters that were erased there, so that what is typed at their end is words of the row and
/// not part of the property.
#[test]
fn letters_where_somebody_erases_and_folds() {
    let (mut core, mut me, mut you) = windows("- a\n\t- b\n", "a|");
    let at = you.at("|a");
    you.goes(Some(at));
    you.types(at, 1, "");
    you.wishes(What::Fold(Fold::one(PAGE, at.block, true)));
    me.writes("x");
    arrives(&mut core, &mut you, &mut me);
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "x/collapsed:: true\n\tb\n");
}

#[test]
fn a_composing_row_is_left_alone() {
    let (mut core, mut me, mut you) = windows("- ab\n- c\n", "ab|");
    let row = me.block("ab");
    me.near.hold(1, row);
    me.writes("n");
    you.goes(Some(you.at("|ab")));
    you.writes("YY");
    you.wishes(What::Indent(Indent { page: PAGE, blocks: vec![you.block("c")] }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- abn|\n\t- c\n");
    me.types(me.at("ab|n"), 3, "né");
    assert_eq!(me.shows(), "- abné|\n\t- c\n");
    let shown = me.near.release();
    me.draw(shown);
    assert_eq!(me.shows(), "- YYabné|\n\t- c\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "YYabné\n\tc\n");
}

#[test]
fn the_text_on_the_screen_counts() {
    let (_, mut me, _) = windows("- ab ab\n", "ab ab|");
    let at = me.at("|ab ab");
    let done = me.near.reads(at, "ab ab", None, 0, now());
    assert!(done.submit.is_empty());
    let done = me.near.reads(at, "ab xb", None, 0, now());
    let What::Type(typed) = &done.submit[0].wish.what else { panic!() };
    assert_eq!((typed.text.as_str(), typed.instead_of.as_ref().map(|l| l.runs[0].len)), ("x", Some(1)));
    assert!(done.shown.rows.is_empty() && done.shown.caret == Some(Caret { at: 4, ..at }));
}

#[test]
fn what_the_core_alone_can_do() {
    let (mut core, mut me, _) = windows("- a\n", "a|");
    me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
    assert!(me.last.waits && me.shows() == "- a|\n");
    let number = me.near.last_number();
    let answers = Answers::Wish { sender: ME, number };
    let runs = core.pages.get(PAGE).unwrap().blocks().next().unwrap().letters(0..1);
    let letters = Letters { page: PAGE, block: me.block("a"), runs };
    let edit = rules::Edit(vec![rules::Change::Erase { letters }]);
    core.revision += 1;
    let (revision, cursor) = (core.revision, Cursor::Selects { page: PAGE, blocks: vec![me.block("a")] });
    me.hear(News::Accepted(Accepted {
        revision,
        answers,
        from: Who::Me,
        because_of: None,
        edit,
        whole: vec![],
        cursor,
        told: vec![],
    }));
    assert_eq!((me.shows().as_str(), me.last.waits), ("- \n", false));
    let block = me.near.rows(1)[0].block;
    assert_eq!(me.last.selected, Some(near::Selected { section: 1, blocks: vec![block] }));
}

/// Undo of what another window did on a page that is not shown here (C14, S108).
#[test]
fn an_act_on_a_page_that_is_not_shown_leaves_the_cursor_and_is_told() {
    let mut core = Core::of(&["- ab\n", "- o\n"]);
    let far = core.pages.get(OTHER).unwrap().blocks().next().unwrap().id;
    let spot = rules::Spot { page: OTHER, block: far, behind: None };
    let wake = rules::Change::Wake { page: OTHER, blocks: vec![far], letters: vec![] };
    for cursor in [Cursor::At(spot), Cursor::Selects { page: OTHER, blocks: vec![far] }] {
        let mut me = Screen::of(&core, ME, &[PAGE]);
        me.goes(Some(me.at("a|b")));
        let caret = me.caret;
        me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
        let answers = Answers::Wish { sender: ME, number: me.near.last_number() };
        core.revision += 1;
        let (revision, edit) = (core.revision, rules::Edit(vec![wake.clone()]));
        let (from, told, whole) = (Who::Me, vec![], vec![]);
        me.hear(News::Accepted(Accepted { revision, answers, from, because_of: None, edit, whole, cursor, told }));
        assert_eq!((me.caret, me.last.selected.as_ref(), me.near.pages()), (caret, None, vec![PAGE]));
        assert!(me.last.asks_answers && me.last.elsewhere.is_empty(), "an answer may still show it");
        me.answers_stand();
        assert_eq!((me.caret, &me.last.elsewhere[..]), (caret, &[OTHER][..]));
        me.writes("x");
        assert_eq!((me.shows().as_str(), me.last.elsewhere.len()), ("- ax|b\n", 0));
    }
}

#[test]
fn what_nobody_wished_for_is_told_in_each_window() {
    let (mut core, mut me, _) = windows("- a\n", "a|");
    let told = |answers| {
        core.revision += 1;
        let (revision, told) = (core.revision, vec![Told::PutBack { page: PAGE }]);
        let (edit, cursor) = (rules::Edit(vec![]), Cursor::Stays);
        let news = Accepted { revision, answers, from: Who::Me, because_of: None, edit, whole: vec![], cursor, told };
        me.hear(News::Accepted(news));
        me.last.told.len()
    };
    let mine = Answers::Wish { sender: ME, number: 1 };
    let answers =
        [Answers::Nobody, mine, Answers::Wish { sender: YOU, number: 1 }, Answers::Ticket { sender: YOU, ticket: 1 }];
    assert_eq!(answers.map(told), [1, 1, 0, 0]);
}

#[test]
fn a_page_that_may_only_be_read() {
    let core = Core::of(&["- a\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at("a|")));
    let News::Page(news) = core.page(PAGE) else { panic!() };
    me.hear(News::Page(PageNews { read_only: Some(ReadOnly::MergeMarkers), ..news }));
    assert_eq!(me.caret, None);
    me.goes(Some(me.at("a|")));
    assert_eq!(me.caret, None);
    me.types(me.at("a|"), 1, "x");
    assert_eq!((me.shows().as_str(), me.out.len()), ("- a\n", 0));
    assert_eq!(me.last.refused, [Reason::ReadOnly(PAGE, ReadOnly::MergeMarkers)]);
}

#[test]
fn a_block_that_is_left_gets_its_due() {
    let (mut core, mut me, mut you) = windows("- a\n- b\n", "|a");
    me.goes(Some(me.at("b|")));
    assert!(me.out.is_empty(), "nothing was written there");
    me.goes(Some(me.at("|a")));
    me.writes("NOW ");
    me.goes(Some(me.at("b|")));
    let Some(What::Leave(leave)) = me.out.last().map(|s| &s.wish.what) else { panic!("{:?}", me.out) };
    assert_eq!(leave.state, None::<State>);
    arrives(&mut core, &mut me, &mut you);
    assert!(core.text(PAGE).starts_with("NOW a/:LOGBOOK:/CLOCK: [2026-07-07 Tue 14:30:05]/:END:"));
    assert_eq!(me.shows(), "- NOW a\n- b|\n");
    // Enter leaves the upper half
    me.goes(Some(me.at("b|")));
    me.enters();
    assert!(matches!(me.out.last().unwrap().wish.what, What::Leave(_)));
}

/// S085: a half-typed name is none yet.
#[test]
fn a_title_that_is_left_is_the_new_name() {
    let (_, mut me, _) = windows("- title:: Dra\n- b\n", "title:: Dra|");
    let retitled = |me: &Screen| {
        let old = |w: &What| if let What::Retitle(r) = w { Some(r.old.clone()) } else { None };
        me.out.iter().filter_map(|s| old(&s.wish.what)).collect::<Vec<_>>()
    };
    me.writes("ft");
    assert_eq!(retitled(&me), [""; 0], "as long as one writes");
    me.goes(Some(me.at("b|")));
    assert_eq!(retitled(&me), ["Dra"]);
    me.writes("c");
    me.goes(Some(me.at("title:: Draft|")));
    me.goes(Some(me.at("bc|")));
    assert_eq!(retitled(&me), ["Dra"], "it is called as before");
}

/// The first row of a page without properties: the title is the page's when he leaves it, and the links follow then.
#[test]
fn a_title_typed_into_the_first_row_is_the_new_name() {
    let (_, mut me, _) = windows("-\n- b\n", "|");
    me.writes("title:: Draft");
    let whats = |me: &Screen| me.out.iter().map(|s| s.wish.what.clone()).collect::<Vec<_>>();
    me.goes(Some(me.at("b|")));
    let sent = whats(&me);
    let [.., What::Leave(_), What::Retitle(retitle)] = &sent[..] else { panic!("{sent:?}") };
    assert_ne!(retitle.old, "Draft");
    assert_eq!(me.shows(), "= title:: Draft\n- b|\n");
}

/// What he writes in the first row while somebody else renames the page gives it no title: as an act of his, that would be one
/// step of Undo with all he wrote there.
#[test]
fn a_page_renamed_from_elsewhere_has_no_new_title() {
    let (mut core, mut me, mut you) = windows("- a\n- b\n", "a|");
    me.writes("b c");
    arrives(&mut core, &mut me, &mut you);
    me.hear(News::Accepted(Accepted {
        revision: core.revision + 1,
        answers: Answers::Wish { sender: YOU, number: 1 },
        from: Who::Me,
        because_of: None,
        edit: Edit(vec![Change::Name { page: PAGE, name: "other".into() }]),
        whole: vec![],
        cursor: Cursor::Stays,
        told: vec![],
    }));
    me.out.clear();
    me.goes(Some(me.at("b|")));
    let whats: Vec<_> = me.out.iter().map(|s| &s.wish.what).collect();
    assert!(matches!(whats[..], [What::Leave(_)]), "{whats:?}");
}

/// Links and file keep the first name over a title that is another page's, and that is over with the next one.
#[test]
fn a_title_that_is_taken_is_settled_by_the_next() {
    let (_, mut me, _) = windows("- title:: Dra\n- b\n", "title:: Dra|");
    me.writes("ft");
    me.goes(Some(me.at("b|")));
    let sent = me.out.last().unwrap().clone();
    let reason = Reason::TitleIsTaken { page: PAGE, name: "Draft".into(), old: "Dra".into() };
    let answers = Answers::Wish { sender: ME, number: sent.number };
    me.hear(News::Refused(Refused { answers, reason: reason.clone() }));
    assert_eq!((&me.last.refused, &me.last.settled), (&vec![reason], &vec![]));
    me.goes(Some(me.at("title:: Draft|")));
    me.writes("y");
    me.goes(Some(me.at("b|")));
    let Some(What::Retitle(retitle)) = me.out.last().map(|s| &s.wish.what) else { panic!("{:?}", me.out) };
    assert_eq!(retitle.old, "Dra", "what the links still say");
    me.hear(News::Settings(Box::default()));
    assert_eq!(me.last.settled, [PAGE]);
    me.hear(News::Settings(Box::default()));
    assert_eq!(me.last.settled, [], "once");
}

/// The author's name in the new block, and the hours in the one above that `leave` writes right behind it.
#[test]
fn an_act_and_the_one_behind_it_add_lines_with_stamps_of_their_own() {
    let (mut core, mut me, mut you) = windows("- his words\n  tine.author:: Neon\n", "|his words");
    me.writes("NOW ");
    me.goes(Some(me.at("NOW his |words")));
    me.enters();
    assert!(matches!(me.out.last().unwrap().wish.what, What::Leave(_)));
    arrives(&mut core, &mut me, &mut you);
    let text = core.text(PAGE);
    assert!(text.contains("CLOCK: [") && text.ends_with("words/tine.author:: Neon\n"), "{text}");
}

#[test]
fn an_author_is_named_at_the_first_of_his_rows() {
    let vera = "tine.author:: Vera";
    let text = format!("- mine\n- a\n  {vera}\n\t- b\n\t  {vera}\n- c\n  tine.author:: Neon\n- d\n  {vera}\n");
    let (mut core, mut me, mut you) = windows(&text, "|mine");
    let authors = |s: &Screen| -> Vec<String> {
        let author = |r: near::Row| r.author.map_or("-".into(), |a| if a.begins { a.name } else { "same".into() });
        s.near.rows(1).into_iter().map(author).collect()
    };
    assert_eq!(authors(&me), ["-", "Vera", "same", "Neon", "Vera"]);
    let block = me.block("c");
    let (seen, page) = (me.near.seen(1, &[block]), PAGE);
    me.wishes(What::Delete(Delete { page, blocks: seen, unseen: false }));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(
        (authors(&me), authors(&you)),
        (vec!["-".into(), "Vera".into(), "same".into(), "same".into()], authors(&me))
    );
}

/// With all that is under a block and in a fold, and back by one Undo.
#[test]
fn authors_are_taken_off() {
    let vera = "tine.author:: Vera";
    let text = format!("- a\n  collapsed:: true\n\t- b\n\t  {vera}\n\t- c\n- d\n  {vera}\n");
    let (mut core, mut me, mut you) = windows(&text, "a|");
    let blocks = me.near.signed(1, &[me.block("a"), me.block("d")]);
    assert_eq!(blocks.len(), 2);
    me.wishes(What::Unsign(Unsign { page: PAGE, blocks }));
    arrives(&mut core, &mut me, &mut you);
    assert!(!core.text(PAGE).contains(vera) && me.near.signed(1, &[me.block("a"), me.block("d")]).is_empty());
    assert_eq!(me.shows(), "+ a|\n- d\n");
}

/// Its own act takes the cursor along to a page on the screen; what is typed next stands there.
#[test]
fn a_block_that_i_move_to_another_page() {
    let mut core = Core::of(&["- a\n- bc\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
    let mut you = Screen::of(&core, YOU, &[PAGE, OTHER]);
    let block = me.block("bc");
    me.goes(Some(me.at("b|c")));
    me.writes("1");
    let to = rules::Place { page: OTHER, under: None, after: None };
    me.wishes(What::Move(Move { page: PAGE, blocks: vec![block], to }));
    arrives(&mut core, &mut me, &mut you); // two files: only the core does it (T17)
    assert_eq!((me.shows().as_str(), me.caret), ("- a\n", Some(Caret { section: 2, block, at: 2 })));
    me.writes("2");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!((core.text(PAGE), core.text(OTHER)), ("a\n".into(), "b12c\no\n".into()));
    assert_eq!(me.caret, Some(Caret { section: 2, block, at: 3 }));
}

/// Each press counts, also when nothing before it has an answer, and the core comes to the same.
#[test]
fn moved_again_and_again_right_after_typing() {
    let (mut core, mut me, mut you) = windows("- a\n- b\n- c\n- d\n", "a|");
    let block = me.block("a");
    let shift = |me: &mut Screen, down| {
        me.wishes(What::Shift(acts::Shift { page: PAGE, blocks: vec![block], down, day: None }))
    };
    me.writes("1");
    shift(&mut me, true);
    shift(&mut me, true);
    me.writes("2");
    shift(&mut me, true);
    shift(&mut me, false);
    assert_eq!(me.shows(), "- b\n- c\n- a12|\n- d\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!((me.shows().as_str(), core.text(PAGE).as_str()), ("- b\n- c\n- a12|\n- d\n", "b\nc\na12\nd\n"));
}

/// An Undo may have put back into the block what `leave` has to deal with, so the block is left like one that was written in.
#[test]
fn a_block_to_which_an_answer_brings_the_cursor_is_left_too() {
    let (mut core, mut me, _) = windows("- a\n- b\n", "b|");
    me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
    let answers = Answers::Wish { sender: ME, number: me.near.last_number() };
    core.revision += 1;
    let cursor = Cursor::At(me.near.spot(me.at("a|")).unwrap());
    let (revision, edit) = (core.revision, rules::Edit(vec![]));
    me.hear(News::Accepted(Accepted {
        revision,
        answers,
        from: Who::Me,
        because_of: None,
        edit,
        whole: vec![],
        cursor,
        told: vec![],
    }));
    assert_eq!(me.shows(), "- a|\n- b\n");
    let a = me.block("a");
    me.goes(Some(me.at("b|")));
    let left = me.out.iter().rev().find_map(|s| if let What::Leave(l) = &s.wish.what { Some(l.block) } else { None });
    assert_eq!(left, Some(a));
    let submitted = me.out.len();
    me.goes(Some(me.at("a|")));
    assert_eq!(me.out.len(), submitted, "nothing was done in b");
}

#[test]
fn what_is_begun_before_the_cursor() {
    let (mut core, mut me, mut you) =
        windows("- see  for dinner\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n  žž\n", "see  for dinner\nžž|");
    assert_eq!(me.near.begun(false), None);
    me.writes(" [[č𝒳");
    let begun = me.near.begun(false).unwrap();
    assert_eq!((begun.what, begun.from.at, begun.to), (page::Opens::Page, 19, 24));
    assert_eq!((begun.typed.as_str(), begun.words.as_str()), ("č𝒳", "č𝒳"));
    // it stays the same one while it is written on, answered, and moved by letters before it
    arrives(&mut core, &mut me, &mut you);
    me.writes("a");
    you.goes(Some(you.at("|see  for dinner\nžž [[č𝒳")));
    you.writes("You ");
    arrives(&mut core, &mut you, &mut me);
    let now = me.near.begun(false).unwrap();
    assert_eq!((now.sign, now.from.at, now.words.as_str()), (begun.sign, 23, "č𝒳a"));
    let part = me.near.part(now.from, now.to).unwrap();
    me.wishes(What::Complete(Complete {
        at: part.at,
        letters: part.letters,
        into: page::Chosen::Page("Ada".to_owned()),
        with_blank: false,
    }));
    arrives(&mut core, &mut me, &mut you);
    assert!(me.shows().ends_with("žž [[Ada]]|\n"), "{}", me.shows());
    assert_eq!(you.shows().replace('|', ""), me.shows().replace('|', ""));
}

#[test]
fn what_is_begun_in_a_word_that_is_composed() {
    let (mut core, mut me, mut you) = windows("- a\n", "a|");
    me.writes(" [[");
    let row = me.at("a [[|");
    me.near.hold(row.section, row.block);
    me.types(row, row.at, "Ga");
    me.types(Caret { at: row.at, ..row }, row.at + 2, "Gar");
    assert_eq!(me.near.begun(false).unwrap().words, "Gar");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(me.near.begun(false).unwrap().to, 7);
}

#[test]
fn selected_letters_are_found_again_also_if_the_first_is_of_several_bytes() {
    let (_, me, _) = windows("- pes ódy žluť\n", "|pes ódy žluť");
    let Caret { section, block, .. } = me.at("|pes ódy žluť");
    for (from, to) in [(4, 7), (8, 12), (0, 5), (4, 5)] {
        let part = me.near.part(Caret { section, block, at: from }, to).unwrap();
        assert_eq!(me.near.stands(section, &part.letters).map(|(at, to)| (at.at, to)), Some((from, to)));
    }
}

#[test]
fn an_address_is_pasted_over_words_with_accents() {
    let (_, mut me, _) = windows("- ř žába ř\n", "|ř žába ř");
    let at = me.at("ř |žába ř");
    me.pastes(at, 6, "https://a.org/b", None);
    assert_eq!(me.shows(), "- ř [žába](https://a.org/b)| ř\n");
}

#[test]
fn selected_letters_are_found_again() {
    let (mut core, mut me, mut you) = windows("- one two\n", "one two|");
    let at = me.at("one |two");
    let part = me.near.part(at, 7).unwrap();
    me.wishes(What::Format(Format { at: part.at, letters: Some(part.letters.clone()), how: page::Formatting::Bold }));
    let stands = |s: &Screen| s.near.stands(1, &part.letters).map(|(from, to)| (from.at, to));
    assert_eq!((me.shows().as_str(), stands(&me)), ("- one **two|**\n", Some((6, 9))));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(stands(&me), Some((6, 9)));
}

#[test]
fn cut_and_pasted_before_the_core_has_heard() {
    let (mut core, mut me, mut you) =
        windows("- a\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t- b\n- c\n- d\n", "d|");
    let copied = me.near.copied(1, &[me.block("a"), me.block("b")]).unwrap();
    assert_eq!(copied.text, "- a\n\t- b");
    let blocks = me.near.seen(1, &[me.block("a")]);
    me.wishes(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
    me.pastes(me.at("d|"), 1, &copied.text, Some(copied.clip));
    me.writes("!");
    assert_eq!(me.shows(), "- c\n- d\n- a\n\t- b!|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "c\nd\na/id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\tb!\n");
    assert_eq!(you.shows(), "- c\n- d\n- a\n\t- b!\n");
}

/// The row stays for the cursor in it (W5), but the clipboard keeps what it has.
#[test]
fn a_block_that_is_gone_is_not_copied() {
    let (mut core, mut me, mut you) = windows("- a\n- c\n", "a|");
    let gone = me.block("a");
    let blocks = you.near.seen(1, &[gone]);
    you.wishes(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.near.copied(1, &[gone]), None);
}

/// A letter typed where it was would bring it back without what stood under it, and no other place gets the cursor.
#[test]
fn who_cuts_all_that_a_place_shows_has_no_cursor_there() {
    let core = Core::of(&["- above\n- R\n\t- under\n"]);
    let mut me = Screen::of_block(&core, ME, PAGE, "R", &[PAGE]);
    me.goes(Some(me.at("R|")));
    let (section, block) = (me.caret.unwrap().section, me.caret.unwrap().block);
    let blocks = me.near.seen(section, &[block]);
    me.wishes(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
    assert_eq!(me.caret, None, "{}", me.shows());
}

/// The other window has not heard of the cut, so it can only make copies; the core moves the blocks.
#[test]
fn what_another_window_has_cut() {
    let (mut core, mut me, mut you) = windows("- a\n- c\n", "c|");
    let copied = me.near.copied(1, &[me.block("a")]).unwrap();
    let blocks = me.near.seen(1, &[me.block("a")]);
    me.wishes(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
    let clip = Clip { is_mine: false, ..copied.clip };
    you.goes(Some(you.at("c|")));
    you.pastes(you.at("c|"), 1, &copied.text, Some(clip));
    you.writes("!");
    assert_eq!(you.shows(), "- a\n- c\n- a!|\n");
    arrives(&mut core, &mut me, &mut you);
    arrives(&mut core, &mut you, &mut me);
    assert_eq!((you.shows().as_str(), me.shows().as_str()), ("- c\n- a!|\n", "- c|\n- a!\n"));
}

#[test]
fn a_pasted_word_is_letters() {
    let (mut core, mut me, mut you) = windows("- ab\n- ```\n  x\n  ```\n", "a|b");
    me.pastes(me.at("a|b"), 2, "one word\r\n", None);
    assert_eq!(me.shows(), "- aone word|\n- ```/x/```\n");
    let code = me.at("```\nx|\n```");
    me.goes(Some(code));
    me.pastes(code, code.at, "- 1\n- 2", None);
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "aone word\n```/x- 1/- 2/```\n");
}

#[test]
fn an_empty_row_under_the_blocks_becomes_the_last_block() {
    let (mut core, mut me, mut you) = windows("- a\n\t- b\n", "a|");
    me.goes_to_the_end();
    assert_eq!((me.shows().as_str(), me.out.len()), ("- a\n\t- b\n? |\n", 0));
    let row = me.caret.unwrap().block;
    let last = rules::Place { page: PAGE, under: None, after: Some(you.block("a")) };
    you.wishes(What::Move(Move { page: PAGE, blocks: vec![you.block("b")], to: last }));
    arrives(&mut core, &mut you, &mut me);
    assert_eq!(me.shows(), "- a\n- b\n? |\n", "it stays under what comes meanwhile");
    me.writes("x");
    assert_eq!((me.shows().as_str(), me.caret.unwrap().block), ("- a\n- b\n- x|\n", row));
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "a\nb\nx\n");
}

#[test]
fn an_empty_row_that_is_left_is_gone() {
    let (_, mut me, _) = windows("- a\n", "a|");
    me.goes_to_the_end();
    me.goes(Some(me.at("a|")));
    assert_eq!((me.shows().as_str(), me.out.len()), ("- a|\n", 0));
}

#[test]
fn an_empty_last_block_is_written_in() {
    let (_, mut me, _) = windows("- a\n\t- \n", "a|");
    me.goes_to_the_end();
    assert_eq!(me.shows(), "- a\n\t- |\n");
}

#[test]
fn enter_in_the_empty_row_under_the_blocks() {
    let (mut core, mut me, mut you) = windows("- a\n", "a|");
    me.goes_to_the_end();
    me.enters();
    me.writes("x");
    assert_eq!(me.shows(), "- a\n- \n- x|\n");
    arrives(&mut core, &mut me, &mut you);
    assert_eq!(core.text(PAGE), "a\n\nx\n");
}

#[test]
fn the_end_of_one_block_with_its_children() {
    let core = Core::of(&["- a\n\t- b\n- c\n"]);
    let mut me = Screen::of_block(&core, ME, PAGE, "a", &[]);
    me.goes_to_the_end();
    assert_eq!(me.shows(), "- a\n\t- b|\n");
}

#[test]
fn numbered_blocks_count_by_themselves() {
    let point = |blanks: &str, words: &str| format!("{blanks}- {words}\n{blanks}  logseq.order-list-type:: number\n");
    let source = [
        point("", "a"),
        point("\t", "b"),
        point("\t\t", "c"),
        point("\t\t", "d"),
        point("\t", "e"),
        point("", "f"),
        "- g\n".to_owned(),
        point("\t", "h"),
        point("", "i"),
    ];
    let (_, mut me, _) = windows(&source.concat(), "f|");
    let numbers = |me: &Screen| {
        let rows = me.near.rows(me.at("g|").section);
        rows.iter().map(|r| format!("{}{}", r.number.clone().unwrap_or_default(), r.text)).collect::<Vec<_>>()
    };
    assert_eq!(numbers(&me), ["1.a", "a.b", "i.c", "ii.d", "b.e", "2.f", "g", "1.h", "1.i"]);
    me.enters();
    assert_eq!(numbers(&me)[5..7], ["2.f", "3."]);
    me.writes("1. ");
    assert_eq!(me.near.list_signs(true), None, "it is one already");
    let i = me.block("i");
    assert!(me.near.is_numbered(i) && !me.near.is_numbered(me.block("g")));
}

#[test]
fn one_dot_blank_alone_in_a_block() {
    let (_, mut me, _) = windows("- a\n- b\n", "a|");
    me.enters();
    me.writes("1.");
    assert_eq!(me.near.list_signs(true), None);
    me.writes(" ");
    assert_eq!(me.near.list_signs(true).unwrap().letters.runs.iter().map(|r| r.len).sum::<u32>(), 3);
    me.writes("x");
    assert_eq!(me.near.list_signs(true), None);
}

/// Asked before something is changed, so also of a block that only its words are shown of, or that no row shows.
#[test]
fn what_is_planned_is_said_by_the_block_itself() {
    let task = "TODO [#A] a\nDEADLINE: <2026-08-01 Sat>";
    let core = Core::of(&[&format!("- R\n  collapsed:: true\n\t- {}\n", task.replace('\n', "\n\t  "))]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let block = core.pages.get(PAGE).unwrap().blocks().nth(1).unwrap().id;
    let words = me.writes_words_of(PAGE, block);
    for section in [1, words] {
        let planned = me.near.planned(section, block).unwrap();
        assert_eq!((planned.priority, planned.scheduled), (Some(page::Priority::A), None));
        assert_eq!(planned.deadline.unwrap().day, page::Day { year: 2026, month: 8, day: 1 });
    }
}

/// A line that is hidden once one has left it is seen as long as one writes in it, and every letter goes there.
#[test]
fn a_line_that_will_be_hidden_is_seen_while_it_is_written() {
    for typed in ["collapsed:: true", "heading:: 2", "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001", "mood:: 2"] {
        let (mut core, mut me, mut you) = windows("- ab\n  created-at:: 17\n  cd\n- ef\n", "ab\ncd|");
        for letter in format!("\n{typed}").chars() {
            me.writes(&letter.to_string());
            arrives(&mut core, &mut me, &mut you);
        }
        let row = |screen: &Screen| screen.rows[&1].iter().find(|r| r.text.starts_with("ab")).unwrap().text.clone();
        assert_eq!((row(&me), row(&you)), (format!("ab\ncd\n{typed}"), format!("ab\ncd\n{typed}")));
        me.goes(Some(me.at("ef|")));
        arrives(&mut core, &mut me, &mut you);
        let left = if typed.starts_with("mood") { format!("ab\ncd\n{typed}") } else { "ab\ncd".to_owned() };
        assert_eq!((row(&me), row(&you)), (left.clone(), left));
        assert!(core.text(PAGE).contains(typed), "{}", core.text(PAGE));
    }
}
