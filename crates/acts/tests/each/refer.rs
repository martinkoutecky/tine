use super::small::*;
use acts::*;

#[test]
fn each_stays_and_a_reference_comes() {
    let before = with_ids("- a\n\t- under\n- b\n  id:: B\n- c\n  collapsed:: true\n\t- d\n");
    let refer = |g: &Graph, to| {
        let blocks = ["b", "under", "a"].map(|line| (g.id(line), with_ids("A").into())).to_vec();
        What::Refer(Refer { page: PAGE, blocks, to })
    };
    let given = "- a\n  id:: A\n\t- under\n- b\n  id:: B\n";
    makes(
        &before,
        |g| refer(g, place(None, Some(g.id("c")))),
        &with_ids(&format!("{given}- c\n  collapsed:: true\n\t- d\n- ((A))\n- ((B))\n")),
    );
    makes(
        &before,
        |g| refer(g, place(Some(g.id("c")), Some(g.id("d")))),
        &with_ids(&format!("{given}- c\n\t- d\n\t- ((A))\n\t- ((B))\n")),
    );
    let mut g = Graph::of("- a\n");
    g.and(OTHER, "pages/o.org", "* x\n");
    let to = rules::Place { page: OTHER, under: None, after: None };
    g.does(What::Refer(Refer { page: PAGE, blocks: vec![(g.id("a"), with_ids("A").into())], to }));
    assert_eq!((g.text(), g.text_of(OTHER)), (with_ids("- a\n  id:: A\n"), with_ids("* ((A))\n* x\n")));
}
