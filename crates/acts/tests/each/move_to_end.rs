use super::small::*;
use acts::*;

fn to_end(g: &Graph, lines: &[&str], to: rules::PageId) -> What {
    What::MoveToEnd(MoveToEnd { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect(), to })
}

/// Behind everything on the page, whatever is nested there, and with all that is under it; as the same blocks.
#[test]
fn onto_another_page() {
    let mut g = Graph::of(&with_ids("- day\n\t- [[O]]\n\t  id:: A\n\t\t- under\n\t- rest\n- ((A))\n"));
    g.and(OTHER, "pages/o.md", "- x\n\t- y\n");
    let block = g.id("[[O]]");
    // seen as an entry of a list: the root of its section
    g.within = Some(block);
    let mut wish = g.wish(to_end(&g, &["[[O]]"], OTHER));
    wish.given.cursor = Cursor::At(g.spot("und|er"));
    g.takes(&wish);
    let there = with_ids("- x\n\t- y\n- [[O]]\n  id:: A\n\t- under\n");
    assert_eq!((g.text(), g.text_of(OTHER)), (with_ids("- day\n\t- rest\n- ((A))\n"), there));
    assert_eq!((g.id("[[O]]"), g.told.len(), g.cursor.clone()), (block, 0, Cursor::Stays));
}

#[test]
fn several_in_their_order() {
    let mut g = Graph::of("- a\n- b\n\t- c\n- d\n");
    g.and(OTHER, "pages/o.md", "");
    g.does(to_end(&g, &["d", "c", "b"], OTHER));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- a\n".into(), "- b\n\t- c\n- d\n".into()));
}

/// Also from where it is the last one already.
#[test]
fn on_its_own_page() {
    let mut g = Graph::of("- a\n\t- b\n- c\n");
    g.does(to_end(&g, &["b"], PAGE));
    assert_eq!(g.text(), "- a\n- c\n- b\n");
    g.does(to_end(&g, &["b"], PAGE));
    assert_eq!(g.text(), "- a\n- c\n- b\n");
    g.does(to_end(&g, &["a"], PAGE));
    assert_eq!(g.text(), "- c\n- b\n- a\n");
}

#[test]
fn in_the_language_of_the_page() {
    let mut g = Graph::of("- **a** [[O]]\n\t- b\n");
    g.and(OTHER, "pages/o.org", "* x\n** y\n");
    g.does(to_end(&g, &["**a** [[O]]"], OTHER));
    assert_eq!((g.text(), g.text_of(OTHER)), (String::new(), "* x\n** y\n* *a* [[O]]\n** b\n".into()));
}

/// What stands before the first bullet is no block and stays.
#[test]
fn not_the_head() {
    let mut g = Graph::of("tags:: [[O]]\n\n- a\n");
    g.and(OTHER, "pages/o.md", "- x\n");
    let head = g.pages.get(PAGE).unwrap().head().id;
    g.does(What::MoveToEnd(MoveToEnd { page: PAGE, blocks: vec![head], to: OTHER }));
    assert_eq!(g.text_of(OTHER), "- x\n");
}
