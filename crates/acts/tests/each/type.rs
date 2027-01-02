use super::small::*;
use acts::*;

#[test]
fn typing() {
    let mut g = Graph::of("- abc\n");
    g.does(What::Type(Type { spot: g.spot("a|bc"), text: "x".into(), instead_of: Some(g.letters("a[b]c")) }));
    assert_eq!(g.with_cursor(), "- ax|c\n");
    g.does(What::Erase(Erase { letters: g.letters("[ax]c") }));
    assert_eq!(g.text(), "- c\n");
}

/// The empty row of a page stands under its blocks (W7).
#[test]
fn typing_into_a_block_that_never_was() {
    for (before, after) in [("", "- x|\n"), ("- a\n\t- b\n", "- a\n\t- b\n- x|\n")] {
        let mut g = Graph::of(before);
        let spot = rules::Spot { page: PAGE, block: rules::BlockId(rules::Stamp::new(9, 0)), behind: None };
        g.does(What::Type(Type { spot, text: "x".into(), instead_of: None }));
        assert_eq!(g.with_cursor(), after);
    }
}

/// Nobody sees these lines when he begins a quote or a list above them.
#[test]
fn what_belongs_to_the_block_stays_so_whatever_is_begun_above_it() {
    let record = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n";
    let types = |g: &mut Graph, line: &str, text: &str| {
        let block = g.id(line);
        let spot = rules::Spot { page: PAGE, block, behind: None };
        g.does(What::Type(Type { spot, text: text.into(), instead_of: None }));
    };
    let mut g = Graph::of(&format!("- a\n  p:: 1\n{record}"));
    types(&mut g, "a", "> ");
    assert_eq!(g.text(), format!("- p:: 1\n{record}  > a\n"));
    let mut g =
        Graph::of("- TODO [#B] a\n  p:: 1\n  id:: 6a3f0c1e-0001-4c2b-9d5a-000000000023\n  :LOGBOOK:\n  :END:\n");
    let at = g.spot("TODO [#B] |a");
    g.does(What::Type(Type { spot: at, text: "> ".into(), instead_of: None }));
    let id = "id:: 6a3f0c1e-0001-4c2b-9d5a-000000000023";
    assert_eq!(g.text(), format!("- TODO [#B] \n  p:: 1\n  > a\n  {id}\n  :LOGBOOK:\n  :END:\n"));
}

/// It is its value at once, as in what a template gives; also where a line follows, and in an Org drawer.
#[test]
fn what_is_typed_behind_an_empty_property_is_its_value() {
    let types = |g: &mut Graph, at: &str, text: &str| {
        let spot = g.spot_in(at);
        g.does(What::Type(Type { spot, text: text.into(), instead_of: None }));
    };
    for (path, before, at, after) in [
        ("pages/a.md", "- a\n  mood::\n", "a\nmood::|", "- a\n  mood:: ha|\n"),
        ("pages/a.md", "- a\n  mood::\n  b:: 1\n", "a\nmood::|", "- a\n  mood:: ha|\n  b:: 1\n"),
        (
            "pages/a.org",
            "* a\n:PROPERTIES:\n:mood:\n:END:\n",
            "a\n:PROPERTIES:\n:mood:|",
            "* a\n:PROPERTIES:\n:mood: ha|\n:END:\n",
        ),
    ] {
        let mut g = Graph::at(path, before);
        types(&mut g, at, "ha");
        assert_eq!(g.with_cursor(), after);
    }
    // whoever has typed the colons himself writes on
    let mut g = Graph::of("- a\n");
    types(&mut g, "a|", "\nstd::");
    types(&mut g, "a\nstd::|", "vector");
    assert_eq!(g.text(), "- a\n  std::vector\n");
}

/// Behind the last sign of a drawer there are words, in a line of their own, and it stays one. Of a time record one sees nothing.
#[test]
fn letters_behind_a_record_leave_it_whole() {
    let record = ":LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30:05]\n:END:";
    for (path, sign, indent) in [("pages/a.md", "- ", "  "), ("pages/a.org", "* ", "")] {
        let lines: String = record.lines().map(|line| format!("{indent}{line}\n")).collect();
        let mut g = Graph::at(path, &format!("{sign}a\n{lines}"));
        g.does(What::Type(Type { spot: g.spot("a|"), text: "ha".into(), instead_of: None }));
        assert_eq!(page::in_file(g.pages.get(PAGE).unwrap())[1].text(), format!("aha\n{record}"));
    }
    let own = "a\n:PROPERTIES:\n:p: 1\n:END:";
    let mut g = Graph::at("pages/a.org", &format!("* {own}\n"));
    g.does(What::Type(Type { spot: g.spot_in(&format!("{own}|")), text: "ha".into(), instead_of: None }));
    assert_eq!(g.found("a").1.text(), format!("{own}\nha"));
}

/// In a row that has only lines one doesn't see, the words get a line above them.
#[test]
fn letters_before_a_hidden_line_leave_it_whole() {
    const ID: &str = "id:: 6a3f0c1e-0001-4c2b-9d5a-000000000001";
    for (before, after) in [
        (format!("- a\n- {ID}\n"), format!("- a\n- xy\n  {ID}\n")),
        (
            format!("- a\n- {ID}\n  :LOGBOOK:\n  CLOCK: [one]\n  :END:\n"),
            format!("- a\n- xy\n  {ID}\n  :LOGBOOK:\n  CLOCK: [one]\n  :END:\n"),
        ),
        ("- a\n- mood:: good\n".into(), "- a\n- xymood:: good\n".into()), // this one he sees
    ] {
        let mut g = Graph::of(&before);
        let block = g.pages.get(PAGE).unwrap().blocks().nth(1).unwrap().id;
        g.does(What::Type(Type {
            spot: rules::Spot { page: PAGE, block, behind: None },
            text: "x".into(),
            instead_of: None,
        }));
        let Cursor::At(spot) = g.cursor else { panic!() };
        g.does(What::Type(Type { spot, text: "y".into(), instead_of: None }));
        assert_eq!(g.text(), after);
    }
}

/// What was typed right before a line of the block's own, whatever letter it is, is no end of the line above: before a date or a
/// record it stands in a line of its own, before a property it is part of its name.
#[test]
fn a_letter_right_before_a_line_of_the_blocks_own() {
    let types = |above: &str, line: &str, below: &str, text: &str| {
        let mut g = Graph::of(&format!("- a{above}\n  {line}{below}\n"));
        let (page, block) = g.found("a");
        let spot = rules::Spot {
            page,
            block: block.id,
            behind: block.behind(block.text().find(line.lines().next().unwrap()).unwrap()),
        };
        g.does(What::Type(Type { spot, text: text.into(), instead_of: None }));
        g.text()
    };
    for text in ["x", "\u{e9}", "\u{5b57}", "`", "xy"] {
        for (above, below) in [("", ""), ("", "\n  b"), ("\n  q:: 2", "")] {
            let line = "DEADLINE: <2026-07-07 Tue>";
            for text in [text.to_owned(), format!("{text}\n")] {
                let bare = text.trim_end();
                assert_eq!(types(above, line, below, &text), format!("- a{above}\n  {bare}\n  {line}{below}\n"));
            }
            assert_eq!(types(above, "p:: 1", below, text), format!("- a{above}\n  {text}p:: 1{below}\n"));
        }
    }
}

/// Round 3170. The logbook reads as an example inside the new quote.
#[test]
fn typing_before_an_org_logbook_preserves_the_drawer_and_the_title() {
    let mut g = Graph::at("pages/a.org", "* TODO [#B] word16‰\nž\n:LOGBOOK:\n:END:\n:LOGBOOK:\n:END:\n");
    let spot = g.spot_in("TODO [#B] word16‰\n|ž");
    g.does(What::Type(Type { spot, text: "> ".into(), instead_of: None }));
    let text = g.text();
    assert!(
        text.contains("word16‰") && text.contains("> ž") && text.matches(":LOGBOOK:\n:END:").count() == 2,
        "{text}"
    );
}

/// Lines of the block's own in every order, and what begins above them would take them in: each stays one, also if the place
/// of one hung on another that moves after it.
#[test]
fn own_lines_in_every_order_stay_when_something_begins_above_them() {
    const LINES: [&str; 5] = [
        "mood:: calm",
        "SCHEDULED: <2026-07-07 Tue>",
        "size:: big",
        "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001",
        ":LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:",
    ];
    let own = |g: &Graph| {
        let page = g.pages.get(PAGE).unwrap();
        let block = &page::in_file(page)[1];
        let own = page::own_in_file(block, page::Kind::Markdown);
        let mut lines: Vec<_> = own
            .into_iter()
            .flat_map(|(_, l)| block.text()[l].split('\n').map(str::to_owned).collect::<Vec<_>>())
            .collect();
        lines.sort();
        lines
    };
    let mut orders: Vec<Vec<&'static str>> = vec![vec![]];
    for line in LINES {
        let with =
            |o: &Vec<&'static str>| (0..=o.len()).map(|at| [&o[..at], &[line], &o[at..]].concat()).collect::<Vec<_>>();
        orders = orders.iter().flat_map(with).collect();
    }
    for order in orders {
        for begun in ["> ", "```\n", "- x\n"] {
            let source = format!("- ab\n  {}\n", order.join("\n  "));
            let mut g = Graph::of(&source);
            let (was, block) = (own(&g), g.id("ab"));
            let mut behind = None;
            for sign in begun.chars() {
                g.does(What::Type(Type {
                    spot: rules::Spot { page: PAGE, block, behind },
                    text: sign.into(),
                    instead_of: None,
                }));
                let Cursor::At(spot) = g.cursor else { panic!("no cursor") };
                behind = spot.behind;
            }
            assert_eq!(own(&g), was, "{begun:?} above\n{source}is\n{}", g.text());
        }
    }
}
