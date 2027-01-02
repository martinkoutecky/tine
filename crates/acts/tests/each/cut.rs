use super::small::*;
use acts::*;
use page::PropertyName;
use std::sync::Arc;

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

/// The row above ends in a line that he doesn't want to see: the cursor goes where he sees its end, and what he types there
/// leaves the properties what they are.
#[test]
fn from_the_last_row_to_one_with_hidden_lines() {
    let mut g = Graph::at("pages/6.org", "* words\n:PROPERTIES:\n:seen: 3\n:my-feeling: 17\n:END:\n* tail\n");
    g.hides([PropertyName::of("my-feeling")].into_iter());
    let mut wish = g.wish(What::Cut(Cut { page: PAGE, blocks: g.seen(&["tail"]), unseen: false }));
    wish.given.cursor = Cursor::At(g.spot("tail|"));
    g.takes(&wish);
    let Cursor::At(spot) = g.cursor else { panic!("{:?}", g.cursor) };
    g.does(What::Type(Type { spot, text: "4".into(), instead_of: None }));
    assert_eq!(g.text(), "* words\n:PROPERTIES:\n:seen: 34\n:my-feeling: 17\n:END:\n");
}

/// What stands first then would become the page's own, but for an empty row above it: who doesn't hold it leaves that to the core.
#[test]
fn what_the_page_begins_with_then() {
    let mut g = Graph::of("- a\n\t- under\n- p:: 1\n- b\n");
    let wish = g.wish(What::Cut(Cut { page: PAGE, blocks: g.seen(&["a", "under"]), unseen: false }));
    let all = g.pages.clone();
    g.takes(&wish);
    assert_eq!(g.text(), "-\n- p:: 1\n- b\n");
    let mut held = all.clone();
    held.put(Arc::new(all.get(PAGE).unwrap().cut(&[g.id("b"), wish_root(&wish)])));
    let (directory, settings) = (None, &g.settings);
    let window =
        World { pages: &held, directory, settings, stamps: None, uses: None, gone: None, shut: &[], home: None };
    assert_eq!(act(window, &wish), Outcome::NotHere);
}

fn wish_root(wish: &Wish) -> rules::BlockId {
    let What::Cut(cut) = &wish.what else { unreachable!() };
    cut.blocks[0].block
}
