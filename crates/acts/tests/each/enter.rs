use super::small::*;
use acts::*;

/// Of a text that another has written, both parts have his name; what I write below it has not.
#[test]
fn enter_in_the_words_of_an_agent() {
    let before = "- ab\n  tine.author:: Claude\n";
    let both = "- a\n  tine.author:: Claude\n- b\n  tine.author:: Claude\n";
    makes(before, |g| What::Enter(Enter { spot: g.spot("a|b") }), both);
    makes(before, |g| What::Enter(Enter { spot: g.spot("ab|") }), "- ab\n  tine.author:: Claude\n-\n");
}

#[test]
fn a_tail_of_blanks_has_no_author() {
    let after = "- ab\n  tine.author:: Claude\n-   \n";
    makes("- ab  \n  tine.author:: Claude\n", |g| What::Enter(Enter { spot: g.spot("ab|  ") }), after);
}

/// The name, the time record of the new block and that of the old one, each with stamps of its own: Undo of the join after
/// it takes no letter of another.
#[test]
fn enter_and_leave_and_join_and_back() {
    let mut g = Graph::of("- NOW ab\n  tine.author:: Claude\n");
    let old = g.id("NOW ab");
    g.does(What::Enter(Enter { spot: g.spot("NOW a|b") }));
    g.does(What::Leave(Leave { page: PAGE, block: old, state: None, astray: 0 }));
    let record = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n";
    let split = format!("- NOW a\n  tine.author:: Claude\n{record}- b\n  tine.author:: Claude\n");
    assert_eq!(g.text(), split);
    let mut stamps: Vec<_> = g.pages.iter().flat_map(|p| p.row().to_vec()).flat_map(|b| letters_of(&b)).collect();
    let all = stamps.len();
    stamps.sort();
    stamps.dedup();
    assert_eq!(stamps.len(), all, "two letters have one stamp");
}
fn letters_of(block: &rules::Block) -> Vec<rules::Stamp> {
    let runs = block.letters(0..block.text().len());
    runs.into_iter().flat_map(|r| (0..r.len).map(move |n| r.first.plus(n))).collect()
}

#[test]
fn enter() {
    let cases = [
        ("- blackberry\n- plums\n", "black|berry", "- black\n- |berry\n- plums\n"),
        ("- a\n\t- b\n", "a|", "- a\n\t- |\n\t- b\n"),
        ("- a\n  collapsed:: true\n\t- b\n- c\n", "a|", "- a\n  collapsed:: true\n\t- b\n- |\n- c\n"),
        ("- one two\n  status:: open\n  more\n", "one| two", "- one\n  status:: open\n- | two\n  more\n"),
        ("- a\n", "|a", "-\n- |a\n"),
        // what closed itself stays with its words
        ("- see ((no such)) x\n", "see ((no such|)) x", "- see ((no such))\n- | x\n"),
        ("- [[Tea]]\n", "[[Tea|]]", "- [[Tea]]\n- |\n"),
        ("- #[[Tea]]\n", "#[[Tea|]]", "- #[[Tea]]\n- |\n"),
        ("- [[Green tea]]\n", "[[Green| tea]]", "- [[Green\n- | tea]]\n"),
        ("- a\n\t- b\n\t-\n", "|", "- a\n\t- b\n- |\n"),
        ("- a\n\t-\n\t- b\n", "|", "- a\n\t-\n\t- |\n\t- b\n"),
        ("- ```js\n  x\n  ```\n", "```js|", "- ```js\n  |\n  x\n  ```\n"),
        (
            "- TODO a\n  SCHEDULED: <2026-07-07 Tue>\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 10:00:00]\n  :END:\n",
            "TODO a|",
            "- TODO a\n  SCHEDULED: <2026-07-07 Tue>\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 10:00:00]\n  :END:\n- |\n",
        ),
    ];
    for (before, at, after) in cases {
        let mut g = Graph::of(before);
        g.does(What::Enter(Enter { spot: g.spot(at) }));
        assert_eq!(g.with_cursor(), after, "{before:?} at {at:?}");
    }
}

#[test]
fn enter_on_a_page_without_a_block() {
    let mut g = Graph::of("");
    let never = rules::Spot { page: PAGE, block: rules::BlockId(rules::Stamp::new(9, 0)), behind: None };
    g.does(What::Enter(Enter { spot: never }));
    assert_eq!(g.with_cursor(), "-\n- |\n");
    let mut g = Graph::of("title:: T\n");
    g.does(What::Enter(Enter { spot: g.spot("title:: T|") }));
    assert_eq!(g.with_cursor(), "title:: T\n|\n");
}

/// The row went to another page before the Enter came. Who still sees it here names the new one by this page (C4).
#[test]
fn enter_in_a_row_that_has_gone_to_another_page() {
    for (at, first, then) in [("|a", "-\n- a\n", "- z\n- a\n"), ("a|", "- a\n-\n", "- a\n- z\n")] {
        let mut g = Graph::of("- a\n- b\n");
        g.and(OTHER, "pages/o.md", "");
        let seen = g.spot(at);
        let there = rules::Place { page: OTHER, under: None, after: None };
        g.does(What::Move(Move { page: PAGE, blocks: vec![seen.block], to: there }));
        g.does(What::Enter(Enter { spot: seen }));
        assert_eq!((g.text(), g.text_of(OTHER)), ("- b\n".into(), first.into()));
        let spot = rules::Spot { page: PAGE, block: g.id(""), behind: None };
        g.does(What::Type(Type { spot, text: "z".into(), instead_of: None }));
        assert_eq!((g.text(), g.text_of(OTHER)), ("- b\n".into(), then.into()));
    }
}

/// And all else he does to the new one there is done: a cut that did nothing and said nothing would leave it beside its paste.
#[test]
fn what_is_done_to_the_new_row_of_one_that_has_gone_to_another_page() {
    type Does = fn(&Graph) -> What;
    let does: [(&str, Does); 4] = [
        ("- a\n", |g| What::Cut(Cut { page: PAGE, blocks: g.seen(&["z"]), unseen: false })),
        ("- a\n", |g| What::Delete(Delete { page: PAGE, blocks: g.seen(&["z"]), unseen: false })),
        ("- a\n\t- z\n", |g| What::Indent(Indent { page: PAGE, blocks: vec![g.id("z")] })),
        ("- a\n-\n", |g| {
            let letters = rules::Letters { page: PAGE, block: g.id("z"), runs: g.found("z").1.letters(0..1) };
            let spot = rules::Spot { page: PAGE, block: g.id("z"), behind: None };
            What::Type(Type { spot, text: String::new(), instead_of: Some(letters) })
        }),
    ];
    for (wanted, what) in does {
        let mut g = Graph::of("- a\n- b\n");
        g.and(OTHER, "pages/o.md", "");
        let seen = g.spot("a|");
        let there = rules::Place { page: OTHER, under: None, after: None };
        g.does(What::Move(Move { page: PAGE, blocks: vec![seen.block], to: there }));
        g.does(What::Enter(Enter { spot: seen }));
        let spot = rules::Spot { page: PAGE, block: g.id(""), behind: None };
        g.does(What::Type(Type { spot, text: "z".into(), instead_of: None }));
        g.does(what(&g));
        assert_eq!((g.text(), g.text_of(OTHER)), ("- b\n".into(), wanted.into()));
    }
}

#[test]
fn a_state_that_begins_the_new_block_starts_its_hours() {
    let mut g = Graph::of("- call NOW Ben\n");
    let spot = g.spot("call |NOW Ben");
    g.does(What::Enter(Enter { spot }));
    assert_eq!(g.text(), "- call \n- NOW Ben\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n");
}

#[test]
fn a_list_in_the_text_goes_on() {
    let enter = |text: &'static str| move |g: &Graph| What::Enter(Enter { spot: g.spot_in(text) });
    makes("- buy\n  1. a\n  2. b\n", enter("buy\n1. a|\n2. b"), "- buy\n  1. a\n  2. \n  3. b\n");
    makes("- buy\n  * a\n  id:: x\n- c\n", enter("buy\n* a|"), "- buy\n  * a\n  * \n  id:: x\n- c\n");
    let mut g = Graph::of("- buy\n  * [x] a b\n");
    g.does(enter("buy\n* [x] a| b")(&g));
    assert_eq!(g.with_cursor(), "- buy\n  * [x] a\n  * [ ] |b\n");
    let mut g = Graph::of("- buy\n  * a\n  * \n");
    g.does(enter("buy\n* a\n* |")(&g));
    assert_eq!(g.with_cursor(), "- buy\n  * a\n  |\n");
}

#[test]
fn an_empty_last_line_is_left_for_another_block() {
    let enter = |text: &'static str| {
        move |before: &str| {
            let mut g = Graph::of(before);
            g.does(What::Enter(Enter { spot: g.spot_in(text) }));
            g.with_cursor()
        }
    };
    assert_eq!(enter("```\nx\n|")("- ```\n  x\n  \n  ```\n- z\n"), "- ```\n  x\n  ```\n- |\n- z\n");
    assert_eq!(enter("> a\n> |")("- > a\n  > \n\t- under\n"), "- > a\n\t- |\n\t- under\n");
    assert_eq!(enter("> a|")("- > a\n"), "- > a\n  > |\n");
    let n = "logseq.order-list-type:: number";
    assert_eq!(enter("a\n|")(&format!("- a\n  \n  {n}\n")), format!("- a\n  {n}\n- |\n  {n}\n"));
}

/// It belongs to the block that was closed, not to its words.
#[test]
fn when_a_block_was_closed_stays_with_it() {
    let closed = "  CLOSED: [2026-07-07 Tue 14:00]\n";
    let enter = |g: &Graph| What::Enter(Enter { spot: g.spot("DONE a|") });
    makes(&format!("- DONE a\n{closed}"), enter, &format!("- DONE a\n{closed}-\n"));
    let split = |g: &Graph| What::SplitLines(SplitLines { page: PAGE, block: g.id("DONE a") });
    makes(&format!("- DONE a\n{closed}  b\n"), split, &format!("- DONE a\n{closed}- b\n"));
}

/// Chapter 02: in document mode Enter makes a new line in the text; what goes on by itself goes on.
#[test]
fn enter_in_document_mode() {
    let enter = |before: &str, spot: &str| {
        let mut g = Graph::of(before);
        g.does(What::EnterInText(EnterInText { spot: g.spot_in(spot) }));
        g.with_cursor()
    };
    assert_eq!(enter("- one two\n", "one| two"), "- one\n  | two\n");
    // an empty last line, which only typing makes (the reading of a file drops it): another, and no other block
    let mut g = Graph::of("- one\n- z\n");
    for spot in ["one|", "one\n|"] {
        g.does(What::EnterInText(EnterInText { spot: g.spot_in(spot) }));
    }
    assert_eq!(g.with_cursor(), "- one\n\n  |\n- z\n");
    assert_eq!(enter("- a\n  * b\n", "a\n* b|"), "- a\n  * b\n  * |\n");
    assert_eq!(enter("- > a\n", "> a|"), "- > a\n  > |\n");
    assert_eq!(enter("- ```\n  x\n  \n  ```\n", "```\nx\n|\n```"), "- ```\n  x\n  ```\n- |\n");
}

/// Chapter 03: as in a code editor the next line begins where this one does.
#[test]
fn in_code_the_next_line_stands_in_as_this_one() {
    let enter = |path: &str, before: &str, spot: &str| {
        let mut g = Graph::at(path, before);
        g.does(What::Enter(Enter { spot: g.spot_in(spot) }));
        g.with_cursor()
    };
    assert_eq!(enter("a.md", "- ```\n    \ta\n  ```\n", "```\n  \ta|"), "- ```\n    \ta\n    \t|\n  ```\n");
    assert_eq!(enter("a.md", "- ```\n      a\n  ```\n", "```\n  |  a"), "- ```\n    \n    |  a\n  ```\n");
    let org = "* #+BEGIN_EXAMPLE\n    a\n  #+END_EXAMPLE\n";
    let after = enter("a.org", org, "#+BEGIN_EXAMPLE\n    a|");
    assert!(after.contains("\n    a\n    |\n"), "{after}");
    // a last line with nothing but blanks is an empty one
    assert_eq!(enter("a.md", "- ```\n    a\n    \n  ```\n", "```\n  a\n  |"), "- ```\n    a\n  ```\n- |\n");
}

/// Chapter 02: twice Enter behind the last property seen leaves the drawer; what is not seen below it stays with its block.
#[test]
fn enter_twice_behind_a_property_in_org() {
    for (hidden, below) in [(":id: 6512c1b2-0000-4000-8000-000000000001", ""), (":collapsed: true", "** b\n")] {
        for in_text in [false, true] {
            let before = format!("* a\n:PROPERTIES:\n:b: c\n{hidden}\n:END:\n{below}");
            let mut g = Graph::at("pages/a.org", &before);
            let enter =
                |spot| if in_text { What::EnterInText(EnterInText { spot }) } else { What::Enter(Enter { spot }) };
            g.does(enter(g.spot_in("a\n:PROPERTIES:\n:b: c|\n:END:")));
            // with an empty line it is no drawer, so nothing in it is hidden
            g.does(enter(g.spot_in(&format!("a\n:PROPERTIES:\n:b: c\n|\n{hidden}\n:END:"))));
            assert_eq!(g.text(), format!("{before}* \n"), "{in_text}");
        }
    }
}
