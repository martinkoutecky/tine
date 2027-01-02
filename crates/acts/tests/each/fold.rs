use super::small::*;
use acts::*;

#[test]
fn folding() {
    let mut g = Graph::of("- Notes\n  status:: open\n\t- child\n");
    let fold = |g: &Graph, folded| What::Fold(Fold::one(PAGE, g.id("Notes"), folded));
    g.does(fold(&g, true));
    assert_eq!(g.text(), "- Notes\n  status:: open\n  collapsed:: true\n\t- child\n");
    g.does(fold(&g, false));
    assert_eq!(g.text(), "- Notes\n  status:: open\n\t- child\n");
}

#[test]
fn org_blocks_get_their_drawer() {
    let mut g = Graph::at("pages/a.org", "* a\n** b\n");
    g.does(What::Fold(Fold::one(PAGE, g.id("a"), true)));
    assert_eq!(g.text(), "* a\n:PROPERTIES:\n:collapsed: true\n:END:\n** b\n");
    g.does(What::Enter(Enter { spot: g.spot("a|") }));
    assert_eq!(g.with_cursor(), "* a\n:PROPERTIES:\n:collapsed: true\n:END:\n** b\n* |\n");
}

#[test]
fn a_query_and_an_embed_have_something_under_them() {
    for text in
        ["{{query (task TODO)}}", "{{embed [[there]]}}", "see {{embed ((65f4ea4c-0b8b-4a9e-8f0e-2b8f3c9a1d11))}}"]
    {
        let mut g = Graph::of(&format!("- {text}\n- b\n"));
        g.does(What::Fold(Fold::one(PAGE, g.id("b"), true)));
        assert_eq!(g.text(), format!("- {text}\n- b\n"));
        g.does(What::Fold(Fold::one(PAGE, g.id(text), true)));
        assert_eq!(g.text(), format!("- {text}\n  collapsed:: true\n- b\n"));
    }
}

/// Many at once are one step; the cursor goes to the uppermost fold that hides it.
#[test]
fn many_are_folded_and_opened_at_once() {
    let mut g = Graph::of("- a\n\t- b\n\t\t- c\n- d\n  collapsed:: true\n\t- e\n");
    let shut = vec![g.id("b"), g.id("a")];
    let mut wish = g.wish(What::Fold(Fold { page: PAGE, shut, open: vec![g.id("d")] }));
    wish.given.cursor = Cursor::At(g.spot("c|"));
    g.takes(&wish);
    let folded = "- a|\n  collapsed:: true\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n\t- e\n";
    assert_eq!(g.with_cursor(), folded);
}
