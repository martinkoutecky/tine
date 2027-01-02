//! The properties of the page stay at its head, whatever is done with blocks (chapter 05).
use super::small::*;
use acts::*;
use rules::Spot;

/// What the page says of itself, now and when the file is read again.
fn said(g: &Graph) -> Vec<String> {
    let of = |page: &rules::Page| -> Vec<String> {
        page::properties_of_page(page).iter().map(|p| format!("{}={}", p.name.as_page(), p.value)).collect()
    };
    let now = of(g.pages.get(PAGE).unwrap());
    assert_eq!(now, of(Graph::of(&g.text()).pages.get(PAGE).unwrap()), "{}", g.text());
    now
}

#[test]
fn nothing_done_with_blocks_changes_them() {
    for source in ["- title:: X\n- a\n\t- b\n", "title:: X\n\n- a\n\t- b\n"] {
        let g = Graph::of(source);
        let (first, a, b) = (g.id("title:: X"), g.id("a"), g.id("b"));
        let blocks = |id| vec![id];
        for what in [
            What::Move(Move { page: PAGE, blocks: blocks(b), to: place(None, None) }),
            What::Move(Move { page: PAGE, blocks: blocks(first), to: place(None, Some(a)) }),
            What::Refer(Refer { page: PAGE, blocks: vec![(b, with_ids("A").into())], to: place(None, None) }),
            What::Shift(Shift { page: PAGE, blocks: blocks(a), down: false, day: None }),
            What::Shift(Shift { page: PAGE, blocks: blocks(b), down: false, day: None }),
            What::Shift(Shift { page: PAGE, blocks: blocks(first), down: true, day: None }),
            What::Indent(Indent { page: PAGE, blocks: blocks(a) }),
            What::Nest(Nest { spot: g.spot("a|"), over: None, page: PAGE, block: a, out: false }),
            What::NewBlock(NewBlock { page: PAGE, blocks: blocks(first), at: NewAt::Above }),
            What::NewBlock(NewBlock { page: PAGE, blocks: blocks(first), at: NewAt::Under }),
            What::Duplicate(Duplicate { page: PAGE, blocks: blocks(first), below: false }),
            What::Cut(Cut { page: PAGE, blocks: g.seen(&["title:: X"]), unseen: false }),
            What::Join(Join { page: PAGE, upper: None, lower: a }),
            What::Enter(Enter { spot: g.spot("|title:: X") }),
        ] {
            let mut g = Graph::of(source);
            let wish = g.wish(what.clone());
            if let Outcome::Edited(done) = g.outcome(&wish) {
                g.make(done);
            }
            assert_eq!(said(&g), ["title=X"], "{what:?}\n{}", g.text());
            assert!(g.text().starts_with("title:: X\n"), "{what:?}\n{}", g.text());
        }
    }
    cannot("title:: X\n\n- a\n", |g| What::Enter(Enter { spot: g.spot("|title:: X") }), Reason::OverProperties);
}

/// Moved, or left alone at the top, it stays a block: an empty row stands above it.
#[test]
fn no_block_becomes_them() {
    let first = |g: &Graph| g.id("a");
    let x = |g: &Graph| g.id("x:: 1");
    type Does = Box<dyn Fn(&Graph) -> What>;
    let all: Vec<(&str, Does, &str)> = vec![
        (
            "- a\n- x:: 1\n- c\n",
            Box::new(move |g| What::Move(Move { page: PAGE, blocks: vec![x(g)], to: place(None, None) })),
            "-\n- x:: 1\n- a\n- c\n",
        ),
        (
            "- a\n- x:: 1\n- c\n",
            Box::new(move |g| {
                What::Move(Move { page: PAGE, blocks: vec![first(g)], to: place(None, Some(g.id("c"))) })
            }),
            "-\n- x:: 1\n- c\n- a\n",
        ),
        (
            "- a\n- x:: 1\n- c\n",
            Box::new(move |g| What::Shift(Shift { page: PAGE, blocks: vec![x(g)], down: false, day: None })),
            "-\n- x:: 1\n- a\n- c\n",
        ),
        (
            "- a\n- x:: 1\n",
            Box::new(move |g| What::Delete(Delete { page: PAGE, blocks: g.seen(&["a"]), unseen: false })),
            "-\n- x:: 1\n",
        ),
        (
            "- x:: 1\n\t- a\n",
            Box::new(move |g| What::Delete(Delete { page: PAGE, blocks: g.seen(&["a"]), unseen: false })),
            "-\n- x:: 1\n",
        ),
        (
            "-\n- x:: 1\n",
            Box::new(move |g| What::Join(Join { page: PAGE, upper: Some(g.id("")), lower: x(g) })),
            "-\n- x:: 1\n",
        ),
    ];
    for (before, what, after) in all {
        let mut g = Graph::of(before);
        g.does(what(&g));
        assert_eq!(g.text(), after, "{before:?}");
        assert!(said(&g).is_empty(), "{before:?}");
        assert_eq!(g.pages.get(PAGE).unwrap().blocks().count(), after.lines().count(), "{before:?}");
    }
}

/// A block of another page keeps its name to itself.
#[test]
fn a_page_of_empty_rows_is_not_renamed_by_a_drag() {
    let mut g = Graph::of("-\n-\n");
    g.and(OTHER, "pages/b.md", "- b\n- title:: Ada\n");
    let blocks = vec![g.id("title:: Ada")];
    g.does(What::Move(Move { page: OTHER, blocks, to: place(None, None) }));
    assert_eq!(g.text(), "-\n- title:: Ada\n-\n-\n");
    assert!(said(&g).is_empty());
}

/// The one way: typed into the first row, with nothing under it, and left.
#[test]
fn whoever_types_them_first_has_them_when_he_leaves() {
    for before in ["-\n", "-\n- b\n"] {
        let mut g = Graph::of(before);
        let first = g.pages.get(PAGE).unwrap().blocks().next().unwrap().id;
        let spot = Spot { page: PAGE, block: first, behind: None };
        g.does(What::Type(Type { spot, text: "alias:: book".into(), instead_of: None }));
        assert!(page::properties_of_page(g.pages.get(PAGE).unwrap()).is_empty(), "he is still writing");
        g.does(What::Enter(Enter { spot: g.spot("alias:: book|") })); // a line more, and then a block
        let Cursor::At(spot) = g.cursor else { panic!() };
        g.does(What::Enter(Enter { spot }));
        g.does(What::Leave(Leave { page: PAGE, block: first, state: None, astray: 0 }));
        assert_eq!(said(&g), ["alias=book"], "{}", g.text());
        assert_eq!(g.text(), format!("alias:: book\n\n-\n{}", before.strip_prefix("-\n").unwrap()));
    }
    // not one that has words, blocks under it, or the page's properties above it
    for before in ["- a\n  x:: 1\n", "- x:: 1\n\t- a\n", "y:: 1\n\n- x:: 1\n", "-\n  heading:: 1\n"] {
        let mut g = Graph::of(before);
        let first = g.pages.get(PAGE).unwrap().blocks().next().unwrap().id;
        g.does(What::Leave(Leave { page: PAGE, block: first, state: None, astray: 0 }));
        assert_eq!(g.text(), before);
    }
}
