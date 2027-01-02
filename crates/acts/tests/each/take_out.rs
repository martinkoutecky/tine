use super::small::*;
use acts::*;

fn takes_out(g: &Graph, line: &str) -> What {
    What::TakeOut(TakeOut { page: PAGE, block: g.seen(&[line])[0] })
}

#[test]
fn what_stood_under_it_takes_its_place() {
    let before = "- a\n- Work\n  collapsed:: true\n\t- [[B]]\n\t\t- c\n\t- d\n- e\n";
    makes(before, |g| takes_out(g, "Work"), "- a\n- [[B]]\n\t- c\n- d\n- e\n");
    makes(before, |g| takes_out(g, "[[B]]"), "- a\n- Work\n  collapsed:: true\n\t- c\n\t- d\n- e\n");
    makes(before, |g| takes_out(g, "e"), "- a\n- Work\n  collapsed:: true\n\t- [[B]]\n\t\t- c\n\t- d\n");
}

#[test]
fn a_heading_with_other_words_stays_with_all_it_has() {
    let mut g = Graph::of("- Work\n\t- a\n");
    let wish = takes_out(&g, "Work");
    g.does(What::Type(Type { spot: g.spot("Work|"), text: " and play".into(), instead_of: None }));
    g.does(wish);
    assert_eq!(g.text(), "- Work and play\n\t- a\n");
}
