//! An act stays within the root of its section (C15): the section of the block `R`, or of an empty one.
use super::small::*;
use acts::*;

/// The outline, seen from the block with this first line.
fn seen_from(root: &str, before: &str) -> Graph {
    let mut g = Graph::of(before);
    g.within = Some(g.id(root));
    g
}
fn blocks(g: &Graph, lines: &[&str]) -> Vec<rules::BlockId> {
    lines.iter().map(|l| g.id(l)).collect()
}
fn refuses_and_does_elsewhere(g: &mut Graph, what: What) {
    assert_eq!(g.refuses(what.clone()), Reason::CannotGoThere, "{what:?}");
    let elsewhere = g.id("above");
    for within in [None, Some(elsewhere)] {
        let root = std::mem::replace(&mut g.within, within);
        let wish = g.wish(what.clone());
        assert!(matches!(g.outcome(&wish), Outcome::Edited(_)), "{what:?} seen from {within:?}");
        g.within = root;
    }
}

#[test]
fn enter() {
    let cases = [
        // always a first child, whether there are children or not, and whether they show elsewhere or not
        ("R", "- R\n- z\n", "R|", "- R\n\t- |\n- z\n"),
        ("Rest", "- Rest\n- z\n", "R|est", "- R\n\t- |est\n- z\n"),
        ("R", "- R\n  collapsed:: true\n\t- b\n", "R|", "- R\n  collapsed:: true\n\t- |\n\t- b\n"),
        // at the start its words stay
        ("R", "- a\n\t- R\n\t\t- b\n", "|R", "- a\n\t- R\n\t\t- |\n\t\t- b\n"),
        ("", "- a\n\t-\n", "|", "- a\n\t-\n\t\t- |\n"),
        // an empty last one goes out as far as the root, not over it
        ("R", "- R\n\t- b\n\t-\n", "|", "- R\n\t- b\n\t-\n\t- |\n"),
        ("R", "- R\n\t- b\n\t\t- c\n\t\t-\n", "|", "- R\n\t- b\n\t\t- c\n\t- |\n"),
        // a line of code is one
        ("```js", "- ```js\n  x\n  ```\n", "```js|", "- ```js\n  |\n  x\n  ```\n"),
    ];
    for (root, before, at, after) in cases {
        let mut g = seen_from(root, before);
        g.does(What::Enter(Enter { spot: g.spot(at) }));
        assert_eq!(g.with_cursor(), after, "{before:?} at {at:?}, seen from {root:?}");
    }
}

#[test]
fn nothing_goes_out() {
    let g = &mut seen_from("R", "- above\n\t- in\n- R\n\t- b\n\t\t- c\n\t- d\n- z\n");
    let outdent = |g: &Graph, line| What::Outdent(Outdent { page: PAGE, blocks: blocks(g, &[line]) });
    let shift = |g: &Graph, line, down| What::Shift(Shift { page: PAGE, blocks: blocks(g, &[line]), down, day: None });
    for what in [
        outdent(g, "b"),
        outdent(g, "d"),
        shift(g, "b", false),
        shift(g, "d", true),
        shift(g, "R", true),
        shift(g, "R", false),
        What::Indent(Indent { page: PAGE, blocks: blocks(g, &["R"]) }),
    ] {
        refuses_and_does_elsewhere(g, what);
    }
}

#[test]
fn what_goes_on_within() {
    let before = "- R\n\t- b\n\t\t- c\n\t- d\n- z\n";
    let does = |what: &dyn Fn(&Graph) -> What, after| {
        let mut g = seen_from("R", before);
        g.does(what(&g));
        assert_eq!(g.text(), after);
    };
    does(&|g| What::Outdent(Outdent { page: PAGE, blocks: blocks(g, &["c"]) }), "- R\n\t- b\n\t- c\n\t- d\n- z\n");
    does(&|g| What::Indent(Indent { page: PAGE, blocks: blocks(g, &["d"]) }), "- R\n\t- b\n\t\t- c\n\t\t- d\n- z\n");
    let shift = |g: &Graph, line, down| What::Shift(Shift { page: PAGE, blocks: blocks(g, &[line]), down, day: None });
    does(&|g| shift(g, "c", true), "- R\n\t- b\n\t- d\n\t\t- c\n- z\n");
    does(&|g| shift(g, "d", false), "- R\n\t- d\n\t- b\n\t\t- c\n- z\n");
}

#[test]
fn joining() {
    let join = |g: &Graph, upper, lower| What::Join(Join { page: PAGE, upper: Some(g.id(upper)), lower: g.id(lower) });
    let mut g = seen_from("R", "- a\n- R\n\t- b\n");
    assert_eq!(g.refuses(join(&g, "a", "R")), Reason::NothingAbove);
    g.does(join(&g, "R", "b"));
    assert_eq!(g.with_cursor(), "- a\n- R|b\n");
    // an empty root is the one that stays, else the section would go with it
    let mut g = seen_from("", "- a\n-\n\t- b\n\t- c\n");
    let root = g.id("");
    g.does(join(&g, "", "b"));
    assert_eq!((g.with_cursor().as_str(), g.id("b")), ("- a\n- |b\n\t- c\n", root));
}

#[test]
fn each_line_a_block() {
    let mut g = seen_from("milk", "- milk\n  eggs\n  flour\n\t- fat\n- z\n");
    g.does(What::SplitLines(SplitLines { page: PAGE, block: g.id("milk") }));
    assert_eq!(g.text(), "- milk\n\t- eggs\n\t- flour\n\t- fat\n- z\n");
}

/// A block that went elsewhere before the core did the act is not held by a root it no longer stands under.
#[test]
fn a_root_that_is_not_above_says_nothing() {
    let mut g = seen_from("R", "- a\n\t- b\n- R\n");
    g.does(What::Outdent(Outdent { page: PAGE, blocks: blocks(&g, &["b"]) }));
    assert_eq!(g.text(), "- a\n- b\n- R\n");
}

#[test]
fn pasting() {
    // the root shows what is under it, so its fold stays as it is and the cursor can stand there
    let folded = "- R\n  collapsed:: true\n\t- b\n- z\n";
    let mut g = seen_from("R", folded);
    let at = PasteAt::Spot(g.spot("R|"));
    g.does(What::Paste(Paste { at, text: "- x\n\t- y".into(), instead_of: None, clip: None, is_plain: false }));
    assert_eq!(g.with_cursor(), "- R\n  collapsed:: true\n\t- x\n\t\t- y|\n\t- b\n- z\n");
    let mut g = seen_from("R", folded);
    let at = PasteAt::Blocks { page: PAGE, blocks: blocks(&g, &["R", "b"]) };
    g.does(What::Paste(Paste { at, text: "- x".into(), instead_of: None, clip: None, is_plain: false }));
    assert_eq!(g.text(), "- R\n  collapsed:: true\n\t- x\n\t- b\n- z\n");
}
