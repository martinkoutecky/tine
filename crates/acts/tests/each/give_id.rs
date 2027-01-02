use super::small::*;
use acts::*;

#[test]
fn an_id_for_a_reference() {
    let gives = |g: &Graph, line: &str| What::GiveId(GiveId { page: PAGE, ids: vec![(g.id(line), A.into())] });
    makes("- a\n  price:: 5\n  words\n", |g| gives(g, "a"), &with_ids("- a\n  price:: 5\n  id:: A\n  words\n"));
    makes(&with_ids("- a\n  id:: B\n"), |g| gives(g, "a"), &with_ids("- a\n  id:: B\n"));
    let mut g = Graph::at("pages/a.org", "* a\n");
    g.does(gives(&g, "a"));
    assert_eq!(g.text(), with_ids("* a\n:PROPERTIES:\n:id: A\n:END:\n"));
}
