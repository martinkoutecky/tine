use super::small::*;
use acts::*;

#[test]
fn moving() {
    let mut g = Graph::of("- a\n\t- b\n- c\n");
    let to = |g: &Graph, under: &str| place(Some(g.id(under)), None);
    assert_eq!(
        g.refuses(What::Move(Move { page: PAGE, blocks: vec![g.id("a")], to: to(&g, "b") })),
        Reason::CannotGoThere
    );
    g.does(What::Move(Move { page: PAGE, blocks: vec![g.id("a")], to: to(&g, "c") }));
    assert_eq!(g.text(), "- c\n\t- a\n\t\t- b\n");
    g.and(OTHER, "pages/o.md", "- x\n");
    let there = rules::Place { page: OTHER, under: None, after: Some(g.id("x")) };
    g.does(What::Move(Move { page: PAGE, blocks: vec![g.id("a")], to: there }));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- c\n".into(), "- x\n- a\n\t- b\n".into()));
}

/// From a Markdown page to an Org page and back: the same blocks, which say the same in the other language.
#[test]
fn between_markdown_and_org() {
    let md = with_ids(
        "- ## TODO **a** [l](https://a.b)\n  id:: A\n\t- b\n\t  * one\n\t\t- c\n\t\t  collapsed:: true\n- ((A))\n",
    );
    let mut g = Graph::of(&md);
    g.and(OTHER, "pages/o.org", "* x\n");
    let (a, c) = (g.id("## TODO **a** [l](https://a.b)"), g.id("c"));
    let to = rules::Place { page: OTHER, under: None, after: Some(g.id("x")) };
    let what = What::Move(Move { page: PAGE, blocks: vec![a], to });
    let mut wish = g.wish(what);
    wish.given.cursor = Cursor::At(g.spot("b|"));
    g.takes(&wish);
    let org = "* x\n* TODO *a* [[https://a.b][l]]\n:PROPERTIES:\n:id: A\n:heading: 2\n:END:\n** b\n+ one\n*** c\n:PROPERTIES:\n:collapsed: true\n:END:\n";
    assert_eq!((g.text(), g.text_of(OTHER)), (with_ids("- ((A))\n"), with_ids(org)));
    assert!(g.told.is_empty(), "the id is still its own: {:?}", g.told);
    assert_eq!(g.cursor, Cursor::Stays, "behind its letter");
    assert_eq!((g.id("TODO *a* [[https://a.b][l]]"), g.id("c")), (a, c));
    g.does(What::Move(Move { page: OTHER, blocks: vec![a], to: place(None, None) }));
    assert_eq!((g.text(), g.text_of(OTHER)), (md, "* x\n".into()));
}

/// The first block of a page that has no file yet: it will be an Org page if the graph says so.
#[test]
fn to_a_page_without_a_file() {
    let mut g = Graph::of("- **a**\n  b:: 1\n");
    g.settings.preferred_kind = page::Kind::Org;
    g.directory = page::Directory::new(&g.settings);
    g.pages.put(std::sync::Arc::new(rules::Page::new(
        OTHER,
        "o".into(),
        page::Kind::Org,
        rules::BlockId(rules::Stamp::new(9, 9)),
    )));
    let to = rules::Place { page: OTHER, under: None, after: None };
    g.does(What::Move(Move { page: PAGE, blocks: vec![g.id("**a**")], to }));
    assert_eq!(g.found("*a*").1.text(), "*a*\n:PROPERTIES:\n:b: 1\n:END:");
}

/// Somebody has deleted what he holds in his hand: he is told that nothing was moved.
#[test]
fn what_is_gone() {
    let mut g = Graph::of("- a\n- b\n- c\n");
    let (a, b, c) = (g.id("a"), g.id("b"), g.id("c"));
    let seen = g.seen(&["c"]);
    g.does(What::Delete(Delete { page: PAGE, blocks: seen, unseen: false }));
    let to = place(None, Some(a));
    let moves = |blocks| What::Move(Move { page: PAGE, blocks, to });
    assert_eq!(g.refuses(moves(vec![c])), Reason::ChangedSince(c));
    let refers =
        What::Refer(Refer { page: PAGE, blocks: vec![(c, "6a3f0c1e-0002-4c2b-9d5a-000000000001".into())], to });
    assert_eq!(g.refuses(refers), Reason::ChangedSince(c));
    g.does(moves(vec![b, c]));
    assert_eq!(g.text(), "- a\n- b\n");
}
