use super::small::*;
use acts::*;

#[test]
fn cutting() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n\t- b\n- see ((A))\n"));
    let blocks = g.seen(&["a", "b"]);
    g.does(What::Type(Type { spot: g.spot("b|"), text: "!".into(), instead_of: None }));
    let (a, b) = (g.id("a"), g.id("b!"));
    g.does(What::Cut(Cut { page: PAGE, blocks, unseen: false }));
    assert_eq!(g.told, [Told::Stayed { page: PAGE, blocks: vec![a, b] }], "what has changed since stays (C6)");
    g.does(What::Cut(Cut { page: PAGE, blocks: g.seen(&["a", "b!"]), unseen: false }));
    assert_eq!(g.text(), "- see ((A))\n".replace('A', A));
    assert_eq!(g.told, [Told::LinksWait { links: 1 }], "the links follow the paste");
}
