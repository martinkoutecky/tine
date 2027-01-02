//! The rules one by one, each through `apply`.
mod small;
use rules::Change::{Erase, Hide, Lead, Move, Put, Remove, Show, Take, Type, Wake};
use rules::{
    BlockId, Change, Edit, Fresh, Letters, Page, PageId, Pages, Place, Run, Spot, Stamp, Stand, Standing, apply,
};
use small::*;
use std::sync::Arc;

fn mine(n: u32) -> Stamp {
    Stamp::new(7, n)
}
fn typed(spot: Spot, first: u32, text: &str) -> rules::Change {
    Type { spot, first: mine(first), text: text.to_owned() }
}
fn fresh(n: u32, text: &str) -> Fresh {
    Fresh { id: BlockId(mine(n)), depth: 0, text: text.to_owned(), first: mine(n + 1) }
}
fn place(under: Option<BlockId>, after: Option<BlockId>) -> Place {
    Place { page: PAGE, under, after }
}
fn on(page: PageId, spot: Spot) -> Spot {
    Spot { page, ..spot }
}

#[test]
fn what_is_put_in_later_stands_directly_behind_the_letter() {
    let p = pages("ab");
    let at = spot(&p, "a|b");
    let p = done(&p, [typed(at, 0, "x"), typed(at, 10, "y")]);
    assert_eq!(shown(&p, PAGE), "ayxb\n");
    let p = done(&p, [typed(spot(&p, "|ayxb"), 20, "z")]);
    assert_eq!(shown(&p, PAGE), "zayxb\n");
}

#[test]
fn a_spot_goes_with_its_letter_into_another_block() {
    let p = pages("abcd");
    let (behind_a, behind_c) = (spot(&p, "a|bcd"), spot(&p, "abc|d"));
    let lower = BlockId(mine(0));
    let below = place(None, Some(behind_a.block));
    let start = Spot { page: PAGE, block: lower, behind: None };
    let split = [Put { place: below, blocks: vec![fresh(0, "")] }, Take { letters: letters(&p, "ab[cd]"), to: start }];
    let p = done(&p, split);
    assert_eq!(shown(&p, PAGE), "ab\ncd\n");
    let p = done(&p, [typed(behind_a, 10, "x"), typed(behind_c, 20, "y")]);
    assert_eq!(shown(&p, PAGE), "axb\ncyd\n");
    // the letters typed at a spot of the old block are found from there as well
    let seen_there = Letters { page: PAGE, block: behind_c.block, runs: vec![Run::new(mine(20), 1)] };
    assert_eq!(shown(&done(&p, [Erase { letters: seen_there }]), PAGE), "axb\ncd\n");
}

/// c went into b, and then with it into a. Who has heard only of the first names his next letters by c, and then by b.
#[test]
fn letters_are_found_from_every_block_on_the_way() {
    let p = pages("a\nb\nc");
    let (a, b, c) = (spot(&p, "a|"), spot(&p, "b|"), spot(&p, "c|"));
    let p = done(&p, [Take { letters: letters(&p, "[c]"), to: b }]);
    let p = done(&p, [Take { letters: letters(&p, "[bc]"), to: a }]);
    let p = done(&p, [typed(c, 0, "x"), typed(Spot { behind: Some(mine(0)), ..b }, 1, "y")]);
    assert_eq!(shown(&p, PAGE), "abcxy\n\n\n");
}

#[test]
fn a_spot_goes_with_its_letter_onto_another_page_and_back() {
    let mut p = pages("ab\n  cd\nef");
    p.put(Arc::new(page(OTHER, "gh")));
    let (at, root) = (spot(&p, "c|d"), id(&p, "ab"));
    let there = Place { page: OTHER, under: Some(id(&p, "gh")), after: None };
    let p = done(&p, [Move { page: PAGE, roots: vec![root], place: there }, typed(at, 0, "x")]);
    assert_eq!((shown(&p, PAGE), shown(&p, OTHER)), ("ef\n".into(), "gh\n  ab\n    cxd\n".into()));
    let back = Move { page: PAGE, roots: vec![root], place: place(None, Some(id(&p, "ef"))) };
    let p = done(&p, [back, typed(at, 10, "y"), typed(on(OTHER, at), 20, "z")]);
    assert_eq!((shown(&p, PAGE), shown(&p, OTHER)), ("ef\nab\n  czyxd\n".into(), "gh\n".into()));
}

/// The mark it leaves on the page that the letters have left says nothing: an act over two files would wait for both.
#[test]
fn a_letter_typed_after_its_neighbours_have_left_the_page_changes_one_page() {
    let mut p = pages("ab");
    p.put(Arc::new(page(OTHER, "gh")));
    let gh = p.get(OTHER).unwrap().blocks().last().unwrap();
    let (behind_b, end) = (spot(&p, "ab|"), Spot { page: OTHER, block: gh.id, behind: gh.behind(2) });
    let p = done(&p, [Take { letters: letters(&p, "a[b]"), to: end }]);
    let after = done(&p, [typed(behind_b, 0, "x")]);
    assert_eq!((shown(&after, PAGE), shown(&after, OTHER)), ("a\n".to_owned(), "ghbx\n".to_owned()));
    assert_eq!(after.differing(&p), [PAGE, OTHER]);
    assert_eq!(after.rewritten(&p), [OTHER]);
}

#[test]
fn a_spot_whose_letter_is_erased_is_where_the_letter_was() {
    let p = pages("abcd");
    let at = spot(&p, "ab|cd");
    let p = done(&p, [Erase { letters: letters(&p, "a[bc]d") }, typed(at, 0, "x")]);
    assert_eq!(shown(&p, PAGE), "axd\n");
}

#[test]
fn letters_are_erased_one_by_one() {
    let p = pages("abcd");
    let erase = Erase { letters: letters(&p, "a[bc]d") };
    let p = done(&p, [typed(spot(&p, "ab|cd"), 0, "new"), erase.clone(), erase]);
    assert_eq!(shown(&p, PAGE), "anewd\n");
}

#[test]
fn a_character_is_never_torn() {
    let p = pages("příliš");
    let all = block(&p, "příliš").letters(0..9)[0];
    let half = Letters { page: PAGE, block: id(&p, "příliš"), runs: vec![Run::new(all.first.plus(1), 1)] };
    let inside = Spot { page: PAGE, block: half.block, behind: Some(all.first.plus(3)) };
    let shown_then = shown(&done(&p, [Erase { letters: half }, typed(inside, 0, "ž")]), PAGE);
    assert!(shown_then.contains('ž') && shown_then.contains('l'), "{shown_then}");
}

#[test]
fn typing_makes_a_block_that_never_was() {
    let p = pages("");
    let at = Spot { page: PAGE, block: BlockId(mine(0)), behind: None };
    let p = done(&p, [typed(at, 1, "a"), typed(Spot { behind: Some(mine(1)), ..at }, 2, "b")]);
    assert_eq!(shown(&p, PAGE), "ab\n");
    let p = pages("old");
    assert_eq!(shown(&done(&p, [typed(at, 1, "a")]), PAGE), "a\nold\n");
}

#[test]
fn typing_wakes_a_block_that_was_removed() {
    let p = pages("ab\n  cd\n  ef");
    let at = spot(&p, "c|d");
    let p = done(&p, [Remove { page: PAGE, blocks: vec![id(&p, "cd"), id(&p, "ab")] }]);
    assert_eq!(shown(&p, PAGE), "ef\n");
    assert_eq!(shown(&done(&p, [typed(at, 0, "x")]), PAGE), "cxd\nef\n");
}

#[test]
fn what_was_taken_away_comes_back_where_it_was() {
    let p = pages("abc\n  de\nfg");
    let (erased, removed) = (letters(&p, "a[b]c"), vec![id(&p, "de")]);
    let gone = done(&p, [Erase { letters: erased.clone() }, Remove { page: PAGE, blocks: removed.clone() }]);
    assert_eq!(shown(&gone, PAGE), "ac\nfg\n");
    let back = done(&gone, [Wake { page: PAGE, blocks: removed, letters: vec![erased] }]);
    assert_eq!(shown(&back, PAGE), "abc\n  de\nfg\n");
}

#[test]
fn a_removed_block_put_again_is_the_same_with_its_letters() {
    let p = pages("ab\ncd");
    let (at, cut) = (spot(&p, "a|b"), id(&p, "ab"));
    let again = Fresh { id: cut, depth: 0, text: "ignored".into(), first: mine(0) };
    let p = done(&p, [Remove { page: PAGE, blocks: vec![cut] }]);
    let p = done(&p, [Put { place: place(Some(id(&p, "cd")), None), blocks: vec![again] }, typed(at, 10, "x")]);
    assert_eq!(shown(&p, PAGE), "cd\n  axb\n");
}

#[test]
fn a_block_that_stands_too_deep_is_lifted() {
    let p = pages("a\n  b\n    c\nd");
    assert_eq!(shown(&done(&p, [Remove { page: PAGE, blocks: vec![id(&p, "a")] }]), PAGE), "b\n  c\nd\n");
    let q = done(&p, [Remove { page: PAGE, blocks: vec![id(&p, "b")] }]);
    assert_eq!(shown(&q, PAGE), "a\n  c\nd\n");
}

#[test]
fn a_block_moves_with_all_that_is_under_it() {
    let p = pages("a\n  b\nc\n  d\ne");
    let to = |under, after| Move { page: PAGE, roots: vec![id(&p, "a")], place: place(under, after) };
    let (c, d) = (id(&p, "c"), id(&p, "d"));
    assert_eq!(shown(&done(&p, [to(None, Some(c))]), PAGE), "c\n  d\na\n  b\ne\n");
    assert_eq!(shown(&done(&p, [to(Some(c), None)]), PAGE), "c\n  a\n    b\n  d\ne\n");
    assert_eq!(shown(&done(&p, [to(Some(c), Some(d))]), PAGE), "c\n  d\n  a\n    b\ne\n");
    // into itself: nothing
    assert_eq!(shown(&done(&p, [to(Some(id(&p, "b")), None)]), PAGE), shown(&p, PAGE));
}

#[test]
fn a_place_is_known_also_by_a_sister_that_is_gone() {
    let p = pages("a\n  b\n  c\nd");
    let behind_b = place(Some(id(&p, "a")), Some(id(&p, "b")));
    let p = done(&p, [Remove { page: PAGE, blocks: vec![id(&p, "b")] }]);
    assert_eq!(shown(&done(&p, [Put { place: behind_b, blocks: vec![fresh(0, "x")] }]), PAGE), "a\n  x\n  c\nd\n");
}

#[test]
fn stamps_that_were_not_used_lead_to_where_the_cursor_was_left() {
    let p = pages("ab");
    let (unused, to) = (BlockId(mine(50)), spot(&p, "a|b"));
    let p = done(&p, [Lead { page: PAGE, stamps: Run::new(unused.0, 1), to }]);
    let p = done(&p, [typed(Spot { page: PAGE, block: unused, behind: None }, 0, "x")]);
    assert_eq!(shown(&p, PAGE), "axb\n");
}

#[test]
fn a_block_made_on_another_page_is_found_from_the_page_it_was_wished_for() {
    let new = fresh(0, "");
    let (id, to) = (new.id, Spot { page: OTHER, block: new.id, behind: None });
    let there = Place { page: OTHER, under: None, after: None };
    let mut p = pages("ab");
    p.put(Arc::new(page(OTHER, "gh")));
    let p = done(&p, [Put { place: there, blocks: vec![new] }, Lead { page: PAGE, stamps: Run::new(id.0, 1), to }]);
    let first = typed(Spot { page: PAGE, block: id, behind: None }, 0, "xz");
    let second = typed(Spot { page: PAGE, block: id, behind: Some(mine(0)) }, 5, "y");
    let p = done(&p, [first, second]);
    assert_eq!((shown(&p, PAGE), shown(&p, OTHER)), ("ab\n".to_owned(), "xyz\ngh\n".to_owned()));
}

/// Such a block, joined to another one while letters are still under way that name the page it was wished for.
#[test]
fn a_block_made_on_another_page_leads_to_where_its_letters_went() {
    let new = fresh(0, "");
    let (id, to) = (new.id, Spot { page: OTHER, block: new.id, behind: None });
    let there = Place { page: OTHER, under: None, after: None };
    let mut p = pages("ab");
    p.put(Arc::new(page(OTHER, "gh")));
    let p = done(&p, [Put { place: there, blocks: vec![new] }, Lead { page: PAGE, stamps: Run::new(id.0, 1), to }]);
    let seen = |behind| Spot { page: PAGE, block: id, behind };
    let p = done(&p, [typed(seen(None), 0, "1")]);
    let letters = Letters { page: OTHER, block: id, runs: vec![Run::new(mine(0), 1)] };
    let gh = p.get(OTHER).unwrap().blocks().last().unwrap();
    let end = Spot { page: OTHER, block: gh.id, behind: gh.behind(2) };
    let p = done(&p, [Take { letters, to: end }, Remove { page: OTHER, blocks: vec![id] }]);
    let p = done(&p, [typed(seen(Some(mine(0))), 5, "2"), typed(seen(Some(mine(5))), 6, "3")]);
    assert_eq!(shown(&p, OTHER), "gh123\n");
}

#[test]
fn what_nobody_knows_changes_nothing() {
    let p = pages("ab");
    let nobody = Letters { page: PAGE, block: BlockId(mine(9)), runs: vec![Run::new(mine(10), 3)] };
    let elsewhere = Spot { page: OTHER, block: BlockId(mine(9)), behind: None };
    let changes = [
        Erase { letters: nobody.clone() },
        Take { letters: nobody.clone(), to: spot(&p, "a|b") },
        typed(elsewhere, 0, "x"),
        Move { page: PAGE, roots: vec![BlockId(mine(9))], place: place(None, None) },
        Remove { page: PAGE, blocks: vec![BlockId(mine(9))] },
        Wake { page: OTHER, blocks: vec![], letters: vec![nobody] },
    ];
    assert_eq!(shown(&done(&p, changes), PAGE), "ab\n");
}

/// Of a block `ab`, `/h`, `cd` with the second line hidden.
#[test]
fn what_is_hidden_stays_where_it_is() {
    let p = pages("ab|/h|cd");
    let all = block(&p, "ab|/h|cd");
    let named = |runs| Letters { page: PAGE, block: all.id, runs };
    let p = done(&p, [Hide { letters: named(all.letters(2..5)) }]);
    assert_eq!(shown(&p, PAGE), "ab|cd\n");
    let hides = |p: &rules::Pages| p.get(PAGE).unwrap().block(all.id).unwrap().whole_text().into_owned();
    // behind one of its letters is behind all of it
    let inside = Spot { page: PAGE, block: all.id, behind: all.behind(4) };
    let typed_there = done(&p, [typed(inside, 0, "x")]);
    assert_eq!((shown(&typed_there, PAGE), hides(&typed_there)), ("abx|cd\n".into(), "ab|/hx|cd".into()));
    // whoever erases or takes all letters of the text from first to last, by their stamps, leaves it
    let whole = || named(all.letters(0..8));
    assert_eq!(hides(&done(&p, [Erase { letters: whole() }])), "|/h");
    let lower = BlockId(mine(0));
    let to = Spot { page: PAGE, block: lower, behind: None };
    let taken =
        done(&p, [Put { place: place(None, Some(all.id)), blocks: vec![fresh(0, "")] }, Take { letters: whole(), to }]);
    assert_eq!((shown(&taken, PAGE), hides(&taken)), ("\nab|cd\n".into(), "|/h".into()));
    // it wakes by `Show` alone, letter for letter
    let woken = done(&p, [Wake { page: PAGE, blocks: vec![], letters: vec![whole()] }]);
    assert_eq!(shown(&woken, PAGE), "ab|cd\n");
    let p = done(&p, [Show { letters: whole() }]);
    assert_eq!(block(&p, "ab|/h|cd").letters(0..8), all.letters(0..8));
}

/// A page on which only something hidden is new or gone says something else: its file is to be written. To hide or to show it
/// alone is no change of what it says.
#[test]
fn what_is_hidden_is_said_all_the_same() {
    let p = pages("ab|/h");
    let all = block(&p, "ab|/h");
    let named = |runs| Letters { page: PAGE, block: all.id, runs };
    let closed = done(&p, [Hide { letters: named(all.letters(2..5)) }]);
    assert_eq!(closed.rewritten(&p), []);
    let without =
        done(&closed, [Show { letters: named(all.letters(2..5)) }, Erase { letters: named(all.letters(2..5)) }]);
    assert_eq!(without.rewritten(&closed), [PAGE]);
}

/// A page that gets another name takes all that its head hides along.
#[test]
fn nothing_hidden_is_left_under_the_old_name() {
    let p = pages("a");
    let page = p.get(PAGE).unwrap();
    let head =
        rules::Block::new(page.head().id, 0, "k:: v".into(), mine(50)).as_head().hiding(std::slice::from_ref(&(0..5)));
    let row = std::iter::once(std::sync::Arc::new(head)).chain(page.blocks().cloned()).collect();
    let page = rules::Page::of(PAGE, "a".into(), "a.md", row);
    assert!(!page.says_nothing());
    assert!(page.left_behind(rules::PageId(mine(60)), "old".into()).says_nothing());
}

/// `...` is a gap, with the depth that the first of those left out has at most.
fn held(page: &Page) -> String {
    let line = |b: &Arc<rules::Block>| {
        let said = if b.is_gap() { "..." } else { b.text() };
        format!("{}{said}\n", "  ".repeat(b.depth.into()))
    };
    page.row()[1..].iter().filter(|b| b.is_gap() || b.standing == Standing::Here).map(line).collect()
}

#[test]
fn a_piece_is_a_block_with_all_under_it_and_what_it_stands_under() {
    let all = pages("a\n  b\n  c\n    d\n      e\n    f\n  g\nh\ni\n");
    let cut = |texts: &[&str]| {
        let pieces: Vec<BlockId> = texts.iter().map(|t| id(&all, t)).collect();
        held(&all.get(PAGE).unwrap().cut(&pieces))
    };
    assert_eq!(cut(&["d"]), "a\n  ...\n  c\n    d\n      e\n    ...\n");
    assert_eq!(cut(&["c", "e", "i"]), "a\n  ...\n  c\n    d\n      e\n    f\n  ...\ni\n");
    assert_eq!(cut(&["a", "h", "i"]), held(all.get(PAGE).unwrap()));
    assert_eq!(cut(&[]), "...\n");
}

#[test]
fn whoever_comes_to_a_gap_is_told() {
    let all = pages("a\n  b\n  c\n    d\n  e\nf\n");
    let page = all.get(PAGE).unwrap().cut(&[id(&all, "c")]);
    let mut some = Pages::default();
    some.put(Arc::new(page.clone()));
    let at = |text: &str| page.position(id(&all, text)).unwrap();
    let is_told = |what: &dyn Fn()| rules::watched(what).1;
    // what a block stands under is known, and all under it; its sisters aren't
    assert!(!is_told(&|| _ = page.parent(at("c"))));
    assert!(!is_told(&|| _ = page.end_of(at("c"))));
    assert!(is_told(&|| _ = page.sister_above(at("c"))));
    assert!(is_told(&|| _ = page.sister_below(at("c"))));
    assert!(is_told(&|| _ = page.blocks().count()));
    // "not held" is no "isn't there", also for who passes it over
    assert_eq!(some.find(PAGE, id(&all, "b")), Stand::NotHeld(PAGE));
    assert!(is_told(&|| _ = some.find(PAGE, id(&all, "b"))));
    // and so it is with what an edit would do beyond the piece
    let removes = |text: &str| Edit(vec![Change::Remove { page: PAGE, blocks: vec![id(&all, text)] }]);
    assert!(!is_told(&|| _ = apply(&some, &removes("d"))));
    assert!(is_told(&|| _ = apply(&some, &removes("a"))));
}
