use super::small::*;
use acts::*;
use page::{Heading, State};
use rules::{BlockId, Spot};

fn heading(g: &Graph, blocks: &[&str], heading: Option<Heading>) -> What {
    let blocks = blocks.iter().map(|b| g.id(b)).collect();
    What::SetHeading(SetHeading { page: PAGE, blocks, heading })
}

#[test]
fn a_level_automatic_and_none() {
    let mut g = Graph::of("- TODO a\n  status:: open\n\t- b\n");
    g.does(heading(&g, &["TODO a", "b"], Some(Heading::Level(2))));
    assert_eq!(g.text(), "- ## TODO a\n  status:: open\n\t- ## b\n");
    g.does(heading(&g, &["## TODO a", "## b"], Some(Heading::Level(3))));
    assert_eq!(g.text(), "- ### TODO a\n  status:: open\n\t- ### b\n");
    g.does(heading(&g, &["### b"], Some(Heading::Auto)));
    assert_eq!(g.text(), "- ### TODO a\n  status:: open\n\t- b\n\t  heading:: true\n");
    g.does(heading(&g, &["### TODO a", "b"], None));
    assert_eq!(g.text(), "- TODO a\n  status:: open\n\t- b\n");
}

#[test]
fn in_org_it_is_a_property() {
    let mut g = Graph::at("pages/a.org", "* a\n");
    g.does(heading(&g, &["a"], Some(Heading::Level(2))));
    assert_eq!(g.text(), "* a\n:PROPERTIES:\n:heading: 2\n:END:\n");
    g.does(heading(&g, &["a"], None));
    assert_eq!(g.text(), "* a\n");
}

/// Signs before a fence, a table or a quote would change what the block is.
#[test]
fn what_begins_with_no_words_keeps_its_first_line() {
    for source in ["- ```\n  x\n  ```\n", "- | a | b |\n  |---|---|\n  | 1 | 2 |\n", "- > q\n  > r\n"] {
        let mut g = Graph::of(source);
        let first = source[2..].lines().next().unwrap();
        assert_eq!(g.refuses(heading(&g, &[first], Some(Heading::Level(1)))), Reason::NoHeading);
        assert_eq!(g.text(), source);
        // with others it stays as it is, and they become headings
        let mut g = Graph::of(&format!("- a\n{source}"));
        g.does(heading(&g, &["a", first], Some(Heading::Level(1))));
        assert_eq!(g.text(), format!("- # a\n{source}"));
    }
    // what follows its depth goes on doing so
    let mut g = Graph::of("- > q\n  heading:: true\n");
    assert_eq!(g.refuses(heading(&g, &["> q"], Some(Heading::Level(1)))), Reason::NoHeading);
}

/// The property would be written, and nothing would look like a heading.
#[test]
fn nor_in_org() {
    for text in ["#+BEGIN_QUOTE\nq\n#+END_QUOTE", "#+BEGIN_SRC js\nx\n#+END_SRC", "| a | b |\n| c | d |"] {
        let source = format!("* {text}\n");
        let mut g = Graph::at("pages/a.org", &source);
        let first = text.lines().next().unwrap();
        assert_eq!(g.refuses(heading(&g, &[first], Some(Heading::Level(2)))), Reason::NoHeading);
        assert_eq!(g.text(), source);
    }
}

/// These are the same behind the signs.
#[test]
fn colour_brackets_and_a_formula_may_be_a_heading() {
    for first in ["<mark>a</mark> b", "<mark>a</mark>", "[:b \"a\"]", "$$x$$"] {
        let mut g = Graph::of(&format!("- {first}\n"));
        g.does(heading(&g, &[first], Some(Heading::Level(1))));
        assert_eq!(g.text(), format!("- # {first}\n"));
        g.does(heading(&g, &[&format!("# {first}")], None));
        assert_eq!(g.text(), format!("- {first}\n"));
    }
    for source in ["- <div>\n  a\n  </div>\n", "- $$\n  x\n  $$\n"] {
        let mut g = Graph::of(source);
        let first = source[2..].lines().next().unwrap();
        assert_eq!(g.refuses(heading(&g, &[first], Some(Heading::Level(1)))), Reason::NoHeading);
        assert_eq!(g.text(), source);
    }
}

#[test]
fn without_words_the_signs_get_a_line() {
    let source = "- background-color:: red\n";
    let mut g = Graph::of(source);
    let blocks = vec![g.id("")]; // one doesn't see it
    let made = |level| What::SetHeading(SetHeading { page: PAGE, blocks: blocks.clone(), heading: level });
    g.does(made(Some(Heading::Level(2))));
    assert_eq!(g.text(), "- ## \n  background-color:: red\n");
    g.does(made(Some(Heading::Level(3))));
    assert_eq!(g.text(), "- ### \n  background-color:: red\n");
    g.does(made(None));
    assert_eq!(g.text(), source);
}

/// A date counts only below the first line.
#[test]
fn a_date_under_signs_alone_stays_a_date() {
    for level in [Some(Heading::Auto), None] {
        let mut g = Graph::of("- ## \n  DEADLINE: <2030-01-08 Tue>\n");
        let blocks = vec![g.id("## ")];
        g.does(What::SetHeading(SetHeading { page: PAGE, blocks, heading: level }));
        assert!(g.text().contains("\n  DEADLINE: <2030-01-08 Tue>\n"), "{}", g.text());
    }
}

/// Its signs may have lost the blank behind them.
#[test]
fn a_state_and_a_priority_leave_a_bare_heading_one() {
    let block = |g: &Graph| g.id("##");
    makes("- ##\n", |g| What::Tick(Tick { page: PAGE, block: block(g) }), "- ## DONE\n");
    let state = Some(State::Todo);
    makes("- ##\n", |g| What::SetState(SetState { page: PAGE, blocks: vec![block(g)], state }), "- ## TODO\n");
    let priority = Some(page::Priority::A);
    let made = |g: &Graph| What::SetPriority(SetPriority { page: PAGE, blocks: vec![block(g)], priority });
    makes("- ##\n", made, "- ## [#A]\n");
}

#[test]
fn a_colour_and_none() {
    let mut g = Graph::of("- a\n- b\n");
    let blocks = vec![g.id("a"), g.id("b")];
    g.does(What::SetColour(SetColour { page: PAGE, blocks: blocks.clone(), colour: Some("green".into()) }));
    assert_eq!(g.text(), "- a\n  background-color:: green\n- b\n  background-color:: green\n");
    g.does(What::SetColour(SetColour { page: PAGE, blocks, colour: None }));
    assert_eq!(g.text(), "- a\n- b\n");
}

/// What is typed next must not stand before the signs, or they would be mere text.
#[test]
fn the_cursor_stays_before_the_words() {
    let mut g = Graph::of("- a\n- \n- \n- ## \n");
    let blocks: Vec<BlockId> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
    let level = Some(Heading::Level(2));
    let made = [
        (0, What::SetHeading(SetHeading { page: PAGE, blocks: vec![blocks[0]], heading: level })),
        (1, What::SetHeading(SetHeading { page: PAGE, blocks: vec![blocks[1]], heading: level })),
        (2, What::SetState(SetState { page: PAGE, blocks: vec![blocks[2]], state: Some(State::Todo) })),
        (3, What::SetState(SetState { page: PAGE, blocks: vec![blocks[3]], state: Some(State::Todo) })),
    ];
    let mut seen = vec![];
    for (at, what) in made {
        let mut wish = g.wish(what);
        wish.given.cursor = Cursor::At(Spot { page: PAGE, block: blocks[at], behind: None });
        if at == 3 {
            wish.given.cursor = Cursor::At(g.spot("## |"));
        }
        g.takes(&wish);
        seen.push(g.with_cursor().lines().nth(at).unwrap().to_owned());
    }
    assert_eq!(seen, ["- ## |a", "- ## |", "- TODO |", "- ## TODO |"]);
}
