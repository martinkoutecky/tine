use super::small::*;
use acts::*;
use page::{copied, print_of};
use rules::{Change, Page, PageId, Spot, Stamp};

fn paste(spot: Spot, text: &str) -> What {
    What::Paste(Paste { at: PasteAt::Spot(spot), text: text.into(), instead_of: None, clip: None, is_plain: false })
}

/// `|` stands where the cursor is, before and after.
fn pastes(before: &str, text: &str, after: &str) {
    let mut g = Graph::of(&before.replace('|', ""));
    let line = before.lines().find(|l| l.contains('|')).unwrap().trim_start().trim_start_matches("- ");
    let line = if line == "-|" { "|" } else { line };
    g.does(paste(g.spot(line), text));
    assert_eq!(g.with_cursor(), after, "{before:?} {text:?}");
}

#[test]
fn where_it_goes() {
    pastes("- a|b\n- c\n", "one", "- aone|b\n- c\n");
    pastes("- a|b\n- c\n", "- x\n\t- y\n- z", "- ab\n- x\n\t- y\n- z|\n- c\n");
    pastes("- a|\n\t- b\n", "- x", "- a\n\t- x|\n\t- b\n");
    pastes("- a|\n  collapsed:: true\n\t- b\n", "- x", "- a\n  collapsed:: true\n\t- b\n- x|\n");
    pastes("- a\n\t- |\n\t- b\n", "- x\n\t- y", "- a\n\t- x\n\t\t- y|\n\t- b\n");
    pastes("- |\n\t- b\n", "- x", "-\n\t- x|\n\t- b\n");
    pastes("- a|\n", "one\n\ntwo", "- a\n- one\n- two|\n");
    pastes("- a|\n", "- x\n  collapsed:: true\n\t- y", "- a\n- x|\n  collapsed:: true\n\t- y\n");
}

#[test]
fn inside_code_all_is_plain() {
    let mut g = Graph::of("- ```\n  a\n  ```\n");
    let (page, block) = g.found("```");
    g.does(paste(Spot { page, block: block.id, behind: block.behind(5) }, "- x\n\n- y"));
    assert_eq!(g.text(), "- ```\n  a- x\n\n  - y\n  ```\n");
}

/// Chapter 02: "exactly the characters, inside the current block".
#[test]
fn as_plain_text() {
    let mut g = Graph::of("- a\n- b\n");
    let at = PasteAt::Blocks { page: PAGE, blocks: vec![g.id("a")] };
    let (text, clip) = ("- x\n\t- y\n\nz".to_owned(), None);
    g.does(What::Paste(Paste { at, text, instead_of: None, clip, is_plain: true }));
    // the file reads a line that begins so as a block, as if it had been typed
    assert_eq!(g.text(), "- a\n- - x\n\t- y\n\n\t  z\n- b\n");
}

#[test]
fn in_a_zoomed_block() {
    let mut g = Graph::of("- a\n- b\n");
    let mut wish = g.wish(paste(g.spot("a|"), "- x"));
    wish.given.within = Some(g.id("a"));
    g.takes(&wish);
    assert_eq!(g.text(), "- a\n\t- x\n- b\n");
}

#[test]
fn over_letters_and_behind_blocks() {
    let mut g = Graph::of("- keep this\n- b\n");
    let over = |g: &Graph, text: &str| {
        let at = PasteAt::Spot(g.spot("keep this|"));
        let instead_of = Some(g.letters("keep[ this]"));
        What::Paste(Paste { at, text: text.into(), instead_of, clip: None, is_plain: false })
    };
    g.does(over(&g, "- x"));
    assert_eq!(g.text(), "- keep\n- x\n- b\n");
    let mut g = Graph::of(BEDS);
    let at = PasteAt::Blocks { page: PAGE, blocks: vec![g.id("Dig"), g.id("Paths")] };
    g.does(What::Paste(Paste { at, text: "- x\n- y".into(), instead_of: None, clip: None, is_plain: false }));
    assert_eq!(g.text(), BEDS.replace("\t- Plant", "\t- x\n\t- y\n\t- Plant"));
    assert_eq!(g.cursor, Cursor::Selects { page: PAGE, blocks: vec![g.id("x"), g.id("y")] });
    // a single empty one gives its place
    for (before, after) in [("- a\n-\n- c\n", "- a\n- x\n- y\n- c\n"), ("- a\n-\n\t- c\n", "- a\n-\n\t- c\n- x\n- y\n")]
    {
        let mut g = Graph::of(before);
        let at = PasteAt::Blocks { page: PAGE, blocks: vec![g.id("")] };
        g.does(What::Paste(Paste { at, text: "- x\n- y".into(), instead_of: None, clip: None, is_plain: false }));
        assert_eq!(g.text(), after);
        assert_eq!(g.cursor, Cursor::Selects { page: PAGE, blocks: vec![g.id("x"), g.id("y")] });
    }
}

#[test]
fn a_page_is_not_renamed_by_a_paste() {
    for before in ["", "-\n"] {
        let mut g = Graph::of(before);
        let page = g.pages.get(PAGE).unwrap();
        let block = page.blocks().next().map_or(rules::BlockId(Stamp::new(7, 1)), |b| b.id);
        g.does(paste(Spot { page: PAGE, block, behind: None }, "title:: Somebody Else\n- x"));
        assert_eq!(g.text(), "-\n- title:: Somebody Else\n- x\n");
        let mut g = Graph::of("-\n");
        g.does(paste(g.spot("|"), "title:: Somebody Else"));
        assert_eq!(g.text(), "-\n- title:: Somebody Else\n");
        let again = Graph::of(&g.text()); // as Tine reads the file the next time
        let page = again.pages.get(PAGE).unwrap();
        assert!(page::properties_of_page(page).is_empty() && page.blocks().count() == 2);
    }
}

#[test]
fn too_much() {
    let deep: String = (0..400).map(|i| format!("{}- x\n", "\t".repeat(i))).collect();
    cannot("- a\n", |g| paste(g.spot("a|"), &deep), Reason::TooLarge);
    cannot("- a\n", |g| paste(g.spot("a|"), &"x".repeat(5_000_000)), Reason::TooLarge);
}

#[test]
fn ids_that_are_taken() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n- see ((A))\n"));
    g.does(paste(g.spot("a|"), &with_ids("- x\n  id:: A\n- y\n  id:: B\n- z\n  id:: B")));
    assert_eq!(g.text(), with_ids("- a\n  id:: A\n- x\n- y\n  id:: B\n- z\n- see ((A))\n"));
    assert_eq!(g.told, [Told::LinksDoNotFollow { links: 1 }]);
}

/// The text and the mark for these blocks, whose lines are all that stand there.
fn clip(g: &Graph, page: PageId, lines: &[&str]) -> (String, Clip) {
    let here: &Page = g.pages.get(page).unwrap();
    let blocks: Vec<_> = lines.iter().map(|l| g.id(l)).collect();
    (copied(here, &[here.position(blocks[0]).unwrap()]), Clip { page, blocks, is_mine: true })
}

fn cut(g: &mut Graph, lines: &[&str]) -> (String, Clip) {
    let clip = clip(g, PAGE, lines);
    g.does(What::Cut(Cut { page: PAGE, blocks: g.seen(lines), unseen: false }));
    clip
}

fn paste_of(spot: Spot, (text, clip): &(String, Clip)) -> What {
    let text = text.replace('\n', "\r\n") + "\r\n";
    What::Paste(Paste { at: PasteAt::Spot(spot), text, instead_of: None, clip: Some(clip.clone()), is_plain: false })
}

#[test]
fn a_cut_moves_the_blocks_themselves() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n\t- b\n\t- c\n- d\n- see ((A))\n"));
    g.and(OTHER, "pages/b.md", "- there\n");
    // a child that went before the cut is no part of it
    g.does(What::Delete(Delete { page: PAGE, blocks: g.seen(&["b"]), unseen: false }));
    let (a, d) = (g.id("a"), g.spot("d|"));
    let clip = cut(&mut g, &["a", "c"]);
    let there = g.spot("there|");
    g.does(paste_of(there, &clip));
    assert_eq!(g.text_of(OTHER), with_ids("- there\n- a\n  id:: A\n\t- c\n"));
    assert_eq!(g.text(), with_ids("- d\n- see ((A))\n"));
    assert_eq!((g.id("a"), &g.told[..]), (a, &[][..]));
    // once more: a copy
    g.does(paste_of(d, &clip));
    assert_eq!(g.text(), with_ids("- d\n- a\n\t- c\n- see ((A))\n"));
    assert_eq!(g.told, [Told::LinksDoNotFollow { links: 1 }]);
}

/// Every block to every row of its page, above and below, with words or empty: it was gone when it came into an empty row
/// below, as rows have other numbers when it has left.
#[test]
fn a_cut_lands_in_every_row() {
    let words = |page: &Page| {
        let mut all: Vec<_> = page.blocks().map(|b| b.text().to_string()).filter(|t| !t.is_empty()).collect();
        all.sort();
        all.concat()
    };
    for (from, to, by_selecting) in (0..81).flat_map(|n| [(n / 9, n % 9, false), (n / 9, n % 9, true)]) {
        let mut g = Graph::of("- a\n\t- b\n- \n- c\n- d\n\t- \n\t- e\n- f\n- \n");
        let page = g.pages.get(PAGE).unwrap();
        let (one, there) = (page.blocks().nth(from).unwrap(), page.blocks().nth(to).unwrap());
        let at = page.position(one.id).unwrap();
        let cut = &page.row()[at..page.end_of(at)];
        let clip = Clip { page: PAGE, blocks: cut.iter().map(|b| b.id).collect(), is_mine: true };
        if clip.blocks.contains(&there.id) || copied(page, &[at]).is_empty() {
            continue;
        }
        let end = Spot { page: PAGE, block: there.id, behind: there.behind(there.text().len()) };
        let mut paste = paste_of(end, &(copied(page, &[at]), clip));
        if let (true, What::Paste(paste)) = (by_selecting, &mut paste) {
            paste.at = PasteAt::Blocks { page: PAGE, blocks: vec![there.id] };
        }
        let blocks = cut.iter().map(|b| Seen { block: b.id, print: print_of(b, page.kind()) }).collect();
        g.does(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
        g.does(paste);
        assert_eq!(words(g.pages.get(PAGE).unwrap()), "abcdef", "{from} to {to}: {}", g.text());
    }
}

#[test]
fn a_copy_is_a_new_block() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n- see ((A))\n"));
    let clip = clip(&g, PAGE, &["a"]);
    g.does(paste_of(g.spot("see ((A))|".replace('A', A).as_str()), &clip));
    assert_eq!(g.text(), with_ids("- a\n  id:: A\n- see ((A))\n- a\n"));
    assert_eq!(g.told, [Told::LinksDoNotFollow { links: 1 }]);
}

#[test]
fn a_mark_that_is_wrong_does_no_harm() {
    let mut g = Graph::of("- a\n- b\n- c\n");
    let (text, clip) = cut(&mut g, &["a"]);
    g.does(paste_of(g.spot("b|"), &("- other".to_owned(), clip.clone())));
    assert_eq!(g.text(), "- b\n- other\n- c\n");
    let nowhere = Clip { page: PageId(Stamp::new(0, 77)), ..clip };
    g.does(paste_of(g.spot("c|"), &(text, nowhere)));
    assert_eq!(g.text(), "- b\n- other\n- c\n- a\n");
}

#[test]
fn a_cut_goes_to_a_page_of_the_other_kind() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n  price:: 5\n\t- b\n- see ((A))\n"));
    g.and(OTHER, "pages/b.org", "* there\n");
    let clip = cut(&mut g, &["a", "b"]);
    g.does(paste_of(g.spot("there|"), &clip));
    let after = with_ids("* there\n* a\n:PROPERTIES:\n:id: A\n:price: 5\n:END:\n** b\n");
    assert_eq!(g.text_of(OTHER), after);
    assert_eq!(g.told, []);
}

/// So it is the same block: pasted once more it is a copy, and letters that come late for it find it.
#[test]
fn what_was_cut_is_the_same_block_on_a_page_of_the_other_kind() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n\t- b\n- see ((A))\n"));
    g.and(OTHER, "pages/b.org", "* there\n");
    let (a, clip) = (g.id("a"), cut(&mut g, &["a", "b"]));
    g.does(paste_of(g.spot("there|"), &clip));
    assert_eq!(g.id("a"), a);
    g.does(paste_of(g.spot("see ((A))|".replace('A', &with_ids("A")).as_str()), &clip));
    assert_eq!(g.text(), with_ids("- see ((A))\n- a\n\t- b\n"));
    assert_eq!(g.told, [Told::LinksDoNotFollow { links: 1 }]);
}

#[test]
fn a_cut_that_would_read_otherwise_there_waits_on() {
    let mut g = Graph::of("- a\n  ** b\n- c\n");
    g.and(OTHER, "pages/b.org", "* there\n");
    let clip = cut(&mut g, &["a"]);
    assert_eq!(g.refuses(paste_of(g.spot("there|"), &clip)), Reason::SaysOtherwiseThere { words: "a".into() });
    assert_eq!(g.text_of(OTHER), "* there\n");
    g.does(paste_of(g.spot("c|"), &clip));
    assert_eq!(g.text(), "- c\n- a\n  ** b\n");
}

/// A line that was begun and left empty is no reason to refuse it.
#[test]
fn an_empty_line_at_the_end_keeps_no_cut_from_a_page_of_the_other_kind() {
    let mut g = Graph::of("- DONE a\n- c\n");
    g.and(OTHER, "pages/b.org", "* there\n");
    g.does(What::EnterInText(EnterInText { spot: g.spot("DONE a|") }));
    let clip = cut(&mut g, &["DONE a"]);
    g.does(paste_of(g.spot("there|"), &clip));
    assert_eq!(g.text_of(OTHER), "* there\n* DONE a\n");
}

/// Also what the clipboard's Markdown has no sign for.
#[test]
fn a_copy_in_org_says_the_same_in_org() {
    let blocks = "* a *bold* _under_ =v=\n:PROPERTIES:\n:price: 5\n:END:\n** #+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE\n";
    let mut g = Graph::at("pages/a.org", &format!("{blocks}* end\n"));
    let copy = clip(&g, PAGE, &["a *bold* _under_ =v=", "#+BEGIN_EXAMPLE"]);
    g.does(paste_of(g.spot("end|"), &copy));
    assert_eq!(g.text(), format!("{blocks}* end\n{blocks}"));
}

/// What is typed behind letters that only the window had, as it did not know all, comes to the cursor (C4).
#[test]
fn letters_behind_a_paste_that_became_another() {
    let mut g = Graph::of("- a\n- b\n");
    let clip = cut(&mut g, &["a"]);
    let wish = g.wish(paste_of(g.spot("b|"), &clip));
    let What::Paste(ahead) = &wish.what else { unreachable!() };
    let ahead = Wish { what: What::Paste(Paste { clip: None, ..ahead.clone() }), ..wish.clone() };
    let Outcome::Edited(ahead) = g.outcome(&ahead) else { panic!() };
    let Cursor::At(spot) = ahead.cursor else { panic!() };
    assert!(ahead.edit.0.iter().any(|c| matches!(c, Change::Put { .. })));
    g.takes(&wish);
    g.does(What::Type(Type { spot, text: "!".into(), instead_of: None }));
    assert_eq!(g.text(), "- b\n- a!\n");
}

/// The cursor stands in front of a line one doesn't see, as that is all there is: what is typed then are words of their own.
#[test]
fn letters_behind_a_paste_of_a_hidden_line() {
    let mut g = Graph::of("- a\n");
    g.does(paste(g.spot("a|"), "- tine.author:: who"));
    let Cursor::At(spot) = g.cursor else { panic!("{:?}", g.cursor) };
    g.does(What::Type(Type { spot, text: "x".into(), instead_of: None }));
    assert_eq!(g.text(), "- a\n- x\n  tine.author:: who\n");
}

/// A code block in a list or a quote ends with its last line: behind that, blocks come in as blocks.
#[test]
fn blocks_behind_code_within_something_else() {
    for before in ["- a\n  * b\n    ```\n    x\n    ```\n", "- > a\n  > \n\n  ```\n  x\n  ```\n  c\n"] {
        let mut g = Graph::of(before);
        let (page, block) = g.found(before[2..].lines().next().unwrap());
        let end = Spot { page, block: block.id, behind: block.behind(block.text().len()) };
        g.does(paste(end, "- one\n- two"));
        assert_eq!(g.text(), format!("{before}- one\n- two\n"));
    }
}
