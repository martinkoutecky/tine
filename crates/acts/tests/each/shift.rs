use super::small::*;
use acts::*;
use rules::{PageId, Stamp};

fn shift(g: &Graph, lines: &[&str], down: bool) -> What {
    What::Shift(Shift { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect(), down, day: None })
}

#[test]
fn past_the_neighbours() {
    makes(
        BEDS,
        |g| shift(g, &["Beds"], true),
        "- Shed\n- Beds\n\t- Dig\n\t  depth:: 30\n\t- Paths\n\t\t- gravel\n\t\t- edging\n\t- Plant\n",
    );
    makes(
        BEDS,
        |g| shift(g, &["Paths"], false),
        "- Beds\n\t- Paths\n\t\t- gravel\n\t\t- edging\n\t- Dig\n\t  depth:: 30\n\t- Plant\n- Shed\n",
    );
    makes("- a\n\t- b\n- c\n\t- d\n", |g| shift(g, &["b"], true), "- a\n- c\n\t- b\n\t- d\n");
    makes("- a\n\t- b\n- c\n\t- d\n", |g| shift(g, &["d"], false), "- a\n\t- b\n\t- d\n- c\n");
    cannot(BEDS, |g| shift(g, &["Beds"], false), Reason::CannotGoThere);
    cannot(BEDS, |g| shift(g, &["Shed"], true), Reason::CannotGoThere);
}

#[test]
fn from_day_to_day() {
    let [today, before, long_ago] = ["journals/2026_07_07.md", "journals/2026_07_05.md", "journals/1999_01_02.md"];
    let mut g = Graph::at(today, "- a\n- b\n\t- c\n");
    g.and(OTHER, before, "- x\n\t- y\n");
    let third = PageId(Stamp::new(0, 3));
    g.and(third, long_ago, "");
    let shift = |g: &Graph, page, line, down| What::Shift(Shift { page, blocks: vec![g.id(line)], down, day: None });
    let texts = |g: &Graph| [PAGE, OTHER, third].map(|p| g.text_of(p));
    g.does(shift(&g, PAGE, "b", true));
    assert_eq!(texts(&g), ["- a\n", "- b\n\t- c\n- x\n\t- y\n", ""]);
    g.does(shift(&g, OTHER, "b", false));
    assert_eq!(texts(&g), ["- a\n- b\n\t- c\n", "- x\n\t- y\n", ""]);
    g.does(shift(&g, OTHER, "x", true));
    assert_eq!(texts(&g)[1..], ["", "- x\n\t- y\n"]);
    assert_eq!(g.refuses(shift(&g, PAGE, "a", false)), Reason::CannotGoThere, "nothing stands above today");
    assert_eq!(g.refuses(shift(&g, third, "x", true)), Reason::CannotGoThere);
    let g = &mut Graph::of("- a\n");
    assert_eq!(g.refuses(shift(g, PAGE, "a", true)), Reason::CannotGoThere, "it is no day");
}

#[test]
fn from_a_markdown_day_to_an_org_day() {
    let mut g = Graph::at("journals/2026_07_07.md", "- a\n- *b*\n  c:: 1\n");
    g.and(OTHER, "journals/2026_07_05.org", "* x\n");
    g.does(shift(&g, &["*b*"], true));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- a\n".into(), "* /b/\n:PROPERTIES:\n:c: 1\n:END:\n* x\n".into()));
    g.does(What::Shift(Shift { page: OTHER, blocks: vec![g.id("/b/")], down: false, day: None }));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- a\n- *b*\n  c:: 1\n".into(), "* x\n".into()));
}

/// A day that only a link names has no file, and stands in the journal all the same: who sees it there means it.
#[test]
fn to_the_day_that_is_seen() {
    let [today, named, before] = ["journals/2026_07_07.md", "2026_07_06", "journals/2026_07_05.md"];
    let mut g = Graph::at(today, "- a\n- b\n");
    g.and(OTHER, before, "- x\n");
    let third = PageId(Stamp::new(0, 3));
    g.named(third, named);
    g.does(What::Shift(Shift { page: PAGE, blocks: vec![g.id("b")], down: true, day: Some(third) }));
    assert_eq!([PAGE, third, OTHER].map(|p| g.text_of(p)), ["- a\n", "- b\n", "- x\n"]);
}

/// What would be other blocks or other properties on a page of the other format stays where it is (Q62).
#[test]
fn what_an_org_day_would_read_otherwise_stays() {
    for (md, org) in [
        ("- a\n  ** b\n", None),
        ("- a\n  :PROPERTIES:\n  :c: 1\n  :END:\n", Some("* a\n:PROPERTIES:\n:c: 1\n:END:\n* x\n")),
        ("- a\n  b\n  c:: 1\n", Some("* a\nb\n:PROPERTIES:\n:c: 1\n:END:\n* x\n")),
    ] {
        let mut g = Graph::at("journals/2026_07_07.md", md);
        g.and(OTHER, "journals/2026_07_05.org", "* x\n");
        let wish = shift(&g, &["a"], true);
        match org {
            Some(org) => {
                g.does(wish);
                assert_eq!(g.text_of(OTHER), org);
            }
            None => {
                assert_eq!(g.refuses(wish), Reason::SaysOtherwiseThere { words: "a".into() }, "{md:?}");
                assert_eq!((g.text(), g.text_of(OTHER)), (md.into(), "* x\n".into()));
            }
        }
    }
    let mut g = Graph::at("journals/2026_07_07.org", "* a\nname:: b\n");
    g.and(OTHER, "journals/2026_07_05.md", "- x\n");
    assert_eq!(g.refuses(shift(&g, &["a"], true)), Reason::SaysOtherwiseThere { words: "a".into() });
}
