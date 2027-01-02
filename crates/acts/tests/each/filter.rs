use super::small::*;
use acts::*;
use page::Filters;

fn filter(with: &[&str], without: &[&str]) -> What {
    let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    What::Filter(Filter { page: PAGE, filters: Filters { with: list(with), without: list(without) } })
}

#[test]
fn filters_of_references() {
    let mut g = Graph::of("icon:: x\n\n- a\n");
    g.does(filter(&["Soil", "TODO"], &["a \"b\""]));
    assert_eq!(g.text(), "icon:: x\nfilters:: {\"soil\" true, \"todo\" true, \"a \\\"b\\\"\" false}\n\n- a\n");
    g.does(filter(&["Soil"], &[]));
    assert_eq!(g.text(), "icon:: x\nfilters:: {\"soil\" true}\n\n- a\n");
    g.does(filter(&[], &[]));
    assert_eq!(g.text(), "icon:: x\n\n- a\n");
}

#[test]
fn in_org_as_it_is_written_there() {
    for (before, first, then) in [
        ("* a\n", "#+filters: {\"soil\" true}\n\n* a\n", "#+filters: {\"tea\" true}\n\n* a\n"),
        (
            "#+title: A\n\n* a\n",
            "#+title: A\n#+filters: {\"soil\" true}\n\n* a\n",
            "#+title: A\n#+filters: {\"tea\" true}\n\n* a\n",
        ),
        (
            ":PROPERTIES:\n:icon: x\n:END:\n\n* a\n",
            ":PROPERTIES:\n:icon: x\n:filters: {\"soil\" true}\n:END:\n\n* a\n",
            ":PROPERTIES:\n:icon: x\n:filters: {\"tea\" true}\n:END:\n\n* a\n",
        ),
    ] {
        let mut g = Graph::at("pages/a.org", before);
        g.does(filter(&["Soil"], &[]));
        assert_eq!(g.text(), first);
        g.does(filter(&["Tea"], &[]));
        assert_eq!(g.text(), then, "the line is found again");
        g.does(filter(&[], &[]));
        assert!(!g.text().contains("filters"));
        assert!(before == "* a\n" || g.text() == before);
    }
}

#[test]
fn on_a_page_without_properties() {
    let mut g = Graph::of("- a\n");
    g.does(filter(&["Soil"], &[]));
    assert_eq!(g.text(), "filters:: {\"soil\" true}\n\n- a\n");
}

#[test]
fn where_the_first_block_speaks_for_the_page() {
    let mut g = Graph::of("- title:: Garden\n  alias:: Plot\n- a\n");
    g.does(filter(&["Soil"], &[]));
    assert_eq!(g.text(), "title:: Garden\nalias:: Plot\nfilters:: {\"soil\" true}\n\n- a\n", "it keeps its names");
    g.does(filter(&[], &[]));
    assert_eq!(g.text(), "title:: Garden\nalias:: Plot\n\n- a\n");
}
