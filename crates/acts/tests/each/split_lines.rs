use super::small::*;
use acts::*;

/// Of the block with the cursor.
fn lines_of(g: &mut Graph, spot: rules::Spot) {
    let mut wish = g.wish(What::SplitLines(SplitLines { page: PAGE, block: spot.block }));
    wish.given.cursor = Cursor::At(spot);
    g.takes(&wish);
}

#[test]
fn each_line_a_block() {
    let record = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 10:00:00]\n  :END:\n";
    let cases = [
        ("- milk\n  eggs\n  flour\n- z\n", "milk|", "- milk|\n- eggs\n- flour\n- z\n".to_owned()),
        // what is under it stays under the first, and all stand side by side at its depth
        (
            "- a\n\t- milk\n\t  eggs\n\t\t- fat\n\t- z\n",
            "mi|lk",
            "- a\n\t- mi|lk\n\t\t- fat\n\t- eggs\n\t- z\n".to_owned(),
        ),
        ("- a\n  collapsed:: true\n  b\n\t- x\n", "a|", "- a|\n  collapsed:: true\n\t- x\n- b\n".to_owned()),
        // its own lines, wherever they stand
        ("- a\n  b\n  status:: open\n  c\n", "a|", "- a|\n  status:: open\n- b\n- c\n".to_owned()),
        ("- status:: open\n  a\n  b\n", "|status:: open", "- |status:: open\n  a\n- b\n".to_owned()),
        (
            &format!("- DOING a\n  SCHEDULED: <2026-07-07 Tue>\n{record}  b\n"),
            "DOING a|",
            format!("- DOING a|\n  SCHEDULED: <2026-07-07 Tue>\n{record}- b\n"),
        ),
        (
            "- a\n  tine.author:: Claude\n  b\n",
            "a|",
            "- a|\n  tine.author:: Claude\n- b\n  tine.author:: Claude\n".to_owned(),
        ),
        // blanks and blank lines are no blocks, an old bullet is the new one
        ("- a\n\n    b\n  \n  c\n", "a|", "- a|\n- b\n- c\n".to_owned()),
        // what is code or a table stays whole
        ("- a\n  ```js\n  x\n\n  y\n  ```\n  b\n", "a|", "- a|\n- ```js\n  x\n\n  y\n  ```\n- b\n".to_owned()),
        (
            "- a\n  | x | y |\n  |---|---|\n  | 1 | 2 |\n\n  b\n",
            "a|",
            "- a|\n- | x | y |\n  |---|---|\n  | 1 | 2 |\n- b\n".to_owned(),
        ),
        ("- a\n  $$\n  x\n  $$\n  c\n", "a|", "- a|\n- $$\n  x\n  $$\n- c\n".to_owned()),
        ("- a\n  <!-- x\n  y -->\n  c\n", "a|", "- a|\n- <!-- x\n  y -->\n- c\n".to_owned()),
        ("- a\n  5 $$ or\n  c\n", "a|", "- a|\n- 5 $$ or\n- c\n".to_owned()),
        (
            "- a\n  #+BEGIN_QUOTE\n  x\n  y\n  #+END_QUOTE\n  b\n",
            "a|",
            "- a|\n- #+BEGIN_QUOTE\n  x\n  y\n  #+END_QUOTE\n- b\n".to_owned(),
        ),
        // also in a quote, and right below one, where they are read as if they were in it
        (
            "- a\n  > p\n  > ```\n  > x\n  > ```\n  > r\n",
            "a|",
            "- a|\n- > p\n- > ```\n  > x\n  > ```\n- > r\n".to_owned(),
        ),
        (
            "- a\n  > #+BEGIN_NOTE\n  > x\n  > #+END_NOTE\n",
            "a|",
            "- a|\n- > #+BEGIN_NOTE\n  > x\n  > #+END_NOTE\n".to_owned(),
        ),
        ("- a\n  > p\n  $$\n  x\n  $$\n  c\n", "a|", "- a|\n- > p\n- $$\n  x\n  $$\n- c\n".to_owned()),
        ("- a\n  * p\n    ```\n    x\n    ```\n", "a|", "- a|\n- * p\n    ```\n    x\n    ```\n".to_owned()),
        // lists of other signs keep them
        ("- 1. a\n  2. b\n  * c\n  > d\n  e\n", "1. a|", "- 1. a|\n- 2. b\n- * c\n- > d\n- e\n".to_owned()),
        // a page that has no bullet at all, and what is of the page
        ("milk\neggs\n", "mi|lk", "- mi|lk\n- eggs\n".to_owned()),
        ("title:: T\n\nmilk\neggs\n\n- z\n", "title:: T|", "title:: T|\n\n- milk\n- eggs\n- z\n".to_owned()),
        ("---\ntitle: T\n---\nmilk\neggs\n", "---|", "---|\ntitle: T\n---\n\n- milk\n- eggs\n".to_owned()),
    ];
    for (before, at, after) in cases {
        let mut g = Graph::of(before);
        let spot = g.spot(at);
        lines_of(&mut g, spot);
        assert_eq!(g.with_cursor(), after, "{before:?}");
    }
    for (one, at) in
        [("- a\n  p:: 1\n", "a|"), ("- ```\n  a\n  b\n  ```\n", "```|"), ("title:: T\n\n- a\n", "title:: T|")]
    {
        let mut g = Graph::of(one);
        let spot = g.spot(at);
        lines_of(&mut g, spot);
        assert_eq!((g.text(), g.cursor), (one.to_owned(), Cursor::Stays), "there is one line");
    }
}

/// As they stand before the block is left, which would make children of them.
#[test]
fn lines_with_dashes_come_side_by_side_too() {
    let mut g = Graph::of("- a\n");
    g.does(What::Type(Type {
        spot: g.spot("a|"),
        text: "\n- b\n\t- c\n\n# d\nTODO e\nNOW f\n".into(),
        instead_of: None,
    }));
    let spot = g.spot("a|");
    lines_of(&mut g, spot);
    let record = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n";
    assert_eq!(g.text(), format!("- a\n- b\n- c\n- # d\n- TODO e\n- NOW f\n{record}"));
}

#[test]
fn the_cursor_stays_at_its_letter_when_lines_become_blocks() {
    let text = "a\n\nbc\n  de\n\n";
    for (at, after) in [
        (0, "- |a\n- bc\n- de\n"),
        (1, "- a|\n- bc\n- de\n"),
        (3, "- a\n- |bc\n- de\n"),
        (4, "- a\n- b|c\n- de\n"),
        (5, "- a\n- bc|\n- de\n"),
        (6, "- a\n- bc\n- |de\n"),
        (9, "- a\n- bc\n- d|e\n"),
        (11, "- a\n- bc\n- de|\n"),
        (12, "- a\n- bc\n- de|\n"),
    ] {
        let mut g = Graph::of("-\n");
        g.does(What::Type(Type { spot: g.spot("|"), text: text.into(), instead_of: None }));
        let (_, block) = g.found("a");
        lines_of(&mut g, rules::Spot { page: PAGE, block: block.id, behind: block.behind(at) });
        assert_eq!(g.with_cursor(), after, "at {at}");
    }
}

#[test]
fn the_first_line_keeps_the_links() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n  b\n- see ((A))\n"));
    let block = g.id("a");
    let spot = g.spot("a|");
    lines_of(&mut g, spot);
    assert_eq!(g.text(), with_ids("- a\n  id:: A\n- b\n- see ((A))\n"));
    assert_eq!((g.id("a"), g.links_to(A)), (block, 1));
}

/// Who still sees the row on this page names the new blocks by this page (C4).
#[test]
fn lines_of_a_row_that_has_gone_to_another_page() {
    let mut g = Graph::of("- a\n  b\n- z\n");
    g.and(OTHER, "pages/o.md", "");
    let what = What::SplitLines(SplitLines { page: PAGE, block: g.id("a") });
    let new = rules::BlockId(g.found("a").1.letters(1..2)[0].first);
    let there = rules::Place { page: OTHER, under: None, after: None };
    g.does(What::Move(Move { page: PAGE, blocks: vec![g.id("a")], to: there }));
    g.does(what);
    g.does(What::Type(Type {
        spot: rules::Spot { page: PAGE, block: new, behind: None },
        text: "x".into(),
        instead_of: None,
    }));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- z\n".into(), "- a\n- xb\n".into()));
}

#[test]
fn lines_in_org() {
    let mut g = Graph::at("pages/a.org", "* a\n:PROPERTIES:\n:price: 5\n:END:\nb\nc\n** d\n");
    let spot = g.spot("a|");
    lines_of(&mut g, spot);
    assert_eq!(g.with_cursor(), "* a|\n:PROPERTIES:\n:price: 5\n:END:\n** d\n* b\n* c\n");
}

/// Each new block gets lines of its own by the rules: there are stamps for them all.
#[test]
fn some_hundred_lines() {
    let name = "tine.author:: somebody whose name is long, as names of agents are";
    let lines: String = (0..500).map(|i| format!("  NOW {i}\n")).collect();
    let mut g = Graph::of(&format!("- a\n  {name}\n{lines}"));
    let spot = g.spot("a|");
    lines_of(&mut g, spot);
    assert_eq!((g.text().matches(name).count(), g.text().matches("CLOCK:").count()), (501, 500));
}
