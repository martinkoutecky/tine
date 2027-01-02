//! What is seen of an Undo: the selection is back in one place, and what is out of sight is told (C14).
mod small;
use acts::*;
use near::{Selected, Undone};
use rules::{BlockId, Change, Edit, PageId, Place, Spot};
use small::*;
use std::collections::HashSet;

/// The core has undone this for `me`.
fn undone(core: &mut Core, me: &mut Screen, edit: Vec<Change>, cursor: Cursor) {
    me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
    let news = answer(core, me, edit, cursor);
    me.hear(news);
    if me.last.asks_answers {
        assert!(me.last.elsewhere.is_empty() && me.last.undone.is_none(), "that isn't known yet");
        me.answers_stand();
    }
}

fn answer(core: &mut Core, me: &Screen, edit: Vec<Change>, cursor: Cursor) -> News {
    let answers = Answers::Wish { sender: ME, number: me.near.last_number() };
    core.revision += 1;
    let (revision, from, edit) = (core.revision, Who::Me, Edit(edit));
    News::Accepted(Accepted { revision, answers, from, because_of: None, edit, whole: vec![], cursor, told: vec![] })
}

fn block_of(core: &Core, page: PageId, nth: usize) -> BlockId {
    core.pages.get(page).unwrap().blocks().nth(nth).unwrap().id
}

/// Moves it to the top of its page: a change that leaves it on the screen.
fn to_top(page: PageId, block: BlockId) -> Vec<Change> {
    vec![Change::Move { page, roots: vec![block], place: Place { page, under: None, after: None } }]
}

/// The page twice in the window: the blocks are selected where they were when they were acted on, wherever Undo was pressed.
#[test]
fn a_selection_comes_back_in_the_place_of_the_act() {
    for section in [1, 2] {
        let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
        let mut me = Screen::of(&core, ME, &[PAGE, PAGE]);
        let b = me.block("b");
        let indent = What::Indent(Indent { page: PAGE, blocks: vec![b] });
        let done = me.near.wish(indent, Expects::Nothing, Some(section), &[b], now());
        me.done(done);
        undone(&mut core, &mut me, to_top(PAGE, b), Cursor::Selects { page: PAGE, blocks: vec![b] });
        assert_eq!(me.last.selected, Some(Selected { section, blocks: vec![b] }));
        assert_eq!(
            me.last.undone,
            Some(Undone {
                section,
                block: b,
                is_late: false,
                rows: vec![(section, b)],
                gone: vec![],
                pages: vec![PAGE]
            })
        );
        // that place is gone, and no screen draws it any more
        me.near.hide(section);
        me.near.wish(What::OfCore(OfCore::Undo(UndoWhich::default())), Expects::Nothing, None, &[], now());
        let news = answer(&mut core, &me, to_top(PAGE, b), Cursor::Selects { page: PAGE, blocks: vec![b] });
        assert_eq!(me.near.hear(news).selected, Some(Selected { section: 3 - section, blocks: vec![b] }));
    }
}

/// The cursor is on a page that is shown, as after a click on a task somewhere else: still what changed is told.
#[test]
fn a_change_on_a_page_that_is_not_shown_is_told_wherever_the_cursor_is() {
    let mut core = Core::of(&["- a\n", "- o\n- p\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let far = block_of(&core, OTHER, 1);
    me.goes(Some(me.at("a|")));
    for cursor in [Cursor::Stays, Cursor::At(rules::Spot { page: PAGE, block: me.block("a"), behind: None })] {
        undone(&mut core, &mut me, to_top(OTHER, far), cursor);
        assert_eq!((&me.last.elsewhere[..], &me.last.undone), (&[OTHER][..], &None));
        assert!(!me.last.changed_there.is_empty() && me.last.changed_there.iter().all(|(page, _)| *page == OTHER));
    }
}

/// The Undo of a cut that was pasted takes the block, with what is under it, back to its old page only to be gone there, as before;
/// and Redo wakes it there only to be taken away. That page is not told. When the cut itself is undone, it is.
#[test]
fn a_page_on_which_a_block_only_passes_by_is_not_told() {
    let mut core = Core::of(&["- a\n- b\n\t- c\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let (b, c) = (me.block("b"), me.block("c"));
    let to = |page| Change::Move {
        page: if page == PAGE { OTHER } else { PAGE },
        roots: vec![b],
        place: Place { page, under: None, after: None },
    };
    let removed = Change::Remove { page: OTHER, blocks: vec![b, c] };
    let woken = Change::Wake { page: OTHER, blocks: vec![b, c], letters: vec![] };
    undone(&mut core, &mut me, vec![to(OTHER), removed], Cursor::Stays);
    assert_eq!((me.shows().as_str(), me.last.elsewhere.len()), ("- a\n", 0));
    undone(&mut core, &mut me, vec![woken.clone(), to(PAGE)], Cursor::Stays);
    assert!(!me.last.elsewhere.contains(&OTHER));
    undone(&mut core, &mut me, vec![to(OTHER)], Cursor::Stays);
    undone(&mut core, &mut me, vec![Change::Remove { page: OTHER, blocks: vec![b, c] }], Cursor::Stays);
    assert_eq!(me.last.elsewhere, [OTHER]);
}

/// What was done without a cursor on the page: it goes back to where it was, on another page, and there nothing has changed.
#[test]
fn a_page_of_which_only_the_cursor_was_is_not_told() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let (far, b) = (block_of(&core, OTHER, 0), me.block("b"));
    let cursor = Cursor::At(rules::Spot { page: OTHER, block: far, behind: None });
    undone(&mut core, &mut me, to_top(PAGE, b), cursor);
    assert_eq!((me.last.elsewhere.len(), me.last.undone.as_ref().map(|u| u.block)), (0, Some(b)));
}

/// Of two days one below the other, one has lost a block by it: the window is told of both, and of the rows that stand.
#[test]
fn a_page_that_lost_something_is_named_beside_the_one_that_got_it() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
    let b = me.block("b");
    let back = Change::Move { page: PAGE, roots: vec![b], place: Place { page: OTHER, under: None, after: None } };
    undone(&mut core, &mut me, vec![back], Cursor::Stays);
    let undone = me.last.undone.as_ref().unwrap();
    assert_eq!((&undone.rows[..], &undone.gone[..]), (&[(2, b)][..], &[(1, b)][..]));
    assert_eq!(HashSet::from_iter(undone.pages.iter().copied()), HashSet::from([PAGE, OTHER]));
}

/// Of a page shown in part, what stands outside of that part is out of sight; what goes from the screen by it was in sight.
#[test]
fn a_part_of_a_page() {
    let mut core = Core::of(&["- above\n- R\n\t- b\n- below\n", "- o\n"]);
    let mut me = Screen::of_block(&core, ME, PAGE, "R", &[]);
    me.goes(Some(me.at("R|")));
    let (below, b) = (block_of(&core, PAGE, 3), me.block("b"));
    undone(&mut core, &mut me, to_top(PAGE, below), Cursor::Stays);
    assert_eq!(me.last.elsewhere, [PAGE]);
    undone(&mut core, &mut me, vec![Change::Remove { page: PAGE, blocks: vec![b] }], Cursor::Stays);
    assert_eq!((me.shows().as_str(), me.last.elsewhere.len()), ("- R|\n", 0));
    assert_eq!(me.last.undone.as_ref().map(|u| u.block), me.caret.map(|c| c.block), "the block is gone: the cursor");
}

/// What others do is not told, nor what one does oneself where one sees it.
#[test]
fn nothing_is_said_of_other_acts() {
    let mut core = Core::of(&["- a\n", "- o\n"]);
    let (mut me, mut you) = (Screen::of(&core, ME, &[PAGE, OTHER]), Screen::of(&core, YOU, &[PAGE]));
    me.goes(Some(me.at("a|")));
    me.writes("b");
    for news in me.sends(&mut core) {
        me.hear(news.clone());
        you.hear(news);
        assert_eq!((&me.last.undone, me.last.elsewhere.len()), (&None, 0));
        assert_eq!((&you.last.undone, you.last.elsewhere.len()), (&None, 0));
    }
}

/// He has gone on before Undo was done: his cursor stays where he writes, and so does what he sees.
#[test]
fn an_undo_that_comes_late_leaves_him_alone() {
    for goes_on in [false, true] {
        let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
        let mut me = Screen::of(&core, ME, &[PAGE]);
        me.goes(Some(me.at("a|")));
        me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
        let b = me.block("b");
        let news = answer(&mut core, &me, to_top(PAGE, b), Cursor::Selects { page: PAGE, blocks: vec![b] });
        if goes_on {
            me.writes("x");
        }
        me.hear(news);
        assert_eq!(me.last.undone.as_ref().map(|u| (u.block, u.is_late)), Some((b, goes_on)));
        assert_eq!(me.last.selected.is_none(), goes_on);
    }
}

/// An entry of the references that was cut is brought back: the text comes first, then the answer that shows it, and then its page,
/// as nobody here has held that since. The cursor goes there, and nothing is said.
#[test]
fn what_comes_back_in_an_answer_is_in_sight() {
    for is_chosen in [false, true] {
        let mut core = Core::of(&["- a\n", "- o\n- p\n"]);
        let p = block_of(&core, OTHER, 1);
        let spot = rules::Spot { page: OTHER, block: p, behind: None };
        let left = if is_chosen { Cursor::Selects { page: OTHER, blocks: vec![p] } } else { Cursor::At(spot) };
        let mut me = Screen::of(&core, ME, &[PAGE]);
        me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
        let news = answer(&mut core, &me, to_top(OTHER, p), left);
        me.hear(news);
        assert!(me.last.asks_answers && me.last.waits && me.last.elsewhere.is_empty());
        let entry = me.shows_block(OTHER, p);
        me.answers_stand();
        assert!(me.last.waits && me.last.elsewhere.is_empty(), "its page is on its way");
        me.hear(core.page(OTHER));
        assert!(!me.last.waits && me.last.elsewhere.is_empty());
        assert_eq!(me.last.undone.as_ref().map(|u| (u.section, u.block, u.is_late)), Some((entry, p, false)));
        let place = (me.last.selected.as_ref().map(|s| s.section), me.last.caret.map(|c| c.section));
        assert_eq!(place, if is_chosen { (Some(entry), None) } else { (None, Some(entry)) });
    }
}

/// Who cuts all of an entry sees it go, wherever the act would leave the cursor.
#[test]
fn what_was_in_sight_and_goes_is_not_told() {
    let core = Core::of(&["- a\n", "- o\n- p\n"]);
    let mut me = Screen::of_block(&core, ME, OTHER, "p", &[]);
    let p = block_of(&core, OTHER, 1);
    let seen = me.near.seen(1, &[p]);
    let done = me.near.wish(
        What::Delete(Delete { page: OTHER, blocks: seen, unseen: false }),
        Expects::Nothing,
        Some(1),
        &[p],
        now(),
    );
    me.done(done);
    assert_eq!((me.last.elsewhere.len(), me.caret), (0, None));
}

/// He has gone on before the answers came: only what is out of sight is told.
#[test]
fn an_answer_that_comes_late_leaves_him_alone() {
    let mut core = Core::of(&["- a\n- b\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let far = block_of(&core, OTHER, 0);
    me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
    let news = answer(&mut core, &me, to_top(OTHER, far), Cursor::Selects { page: OTHER, blocks: vec![far] });
    me.hear(news);
    me.goes(Some(me.at("b|")));
    let entry = me.shows_block(OTHER, far);
    me.answers_stand();
    me.hear(core.page(OTHER));
    assert_eq!((me.last.selected.is_none(), me.last.elsewhere.len()), (true, 0));
    assert_eq!(me.last.undone.as_ref().map(|u| (u.section, u.block, u.is_late)), Some((entry, far, true)));
    assert_eq!(me.caret, Some(me.at("b|")));
}

/// Its table shows what was undone in a row: the rows stay out of the outline, and nothing is told of another page.
#[test]
fn undone_in_a_row_of_a_table() {
    let mut core = Core::of(&["- work\n  tine.view:: table\n\t- a\n\t- b\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let [work, _, b] = [0, 1, 2].map(|nth| block_of(&core, PAGE, nth));
    let section = me.writes_words_of(PAGE, b);
    me.goes(None);
    me.near.hide(section);
    me.rows.remove(&section);
    let place = Place { page: PAGE, under: Some(work), after: None };
    let spot = Spot { page: PAGE, block: b, behind: None };
    undone(&mut core, &mut me, vec![Change::Move { page: PAGE, roots: vec![b], place }], Cursor::At(spot));
    assert_eq!(me.shows(), "- work\n- after\n");
    assert_eq!((me.caret, &me.last.elsewhere, me.last.undone), (None, &vec![], None));
}
