use super::small::*;
use acts::*;
use rules::Letters;

fn replaces(g: &mut Graph, parts: Vec<Letters>, text: &str) {
    g.does(What::Replace(Replace { parts, text: text.into() }));
}

/// S075: all at once, and one Undo.
#[test]
fn many_places_at_once() {
    let mut g = Graph::of("- gray wall, gray door\n- a\n\t- [x](gray.org) gray\n");
    let first = g.found("gray wall, gray door").1;
    let two = |from: usize| Letters { page: PAGE, block: first.id, runs: first.letters(from..from + 4) };
    replaces(&mut g, vec![two(0), two(11)], "grey");
    assert_eq!(g.text(), "- grey wall, grey door\n- a\n\t- [x](gray.org) gray\n");
    assert_eq!(g.told, [Told::Replaced { places: 2 }]);
    let grey = g.letters("[grey ]wall, grey door");
    replaces(&mut g, vec![grey], "");
    assert_eq!(g.text(), "- wall, grey door\n- a\n\t- [x](gray.org) gray\n");
    assert_eq!(g.told, [], "of one place he sees it");
}

/// What is no longer as it was seen is left alone; the others change.
#[test]
fn words_that_have_changed_since() {
    let mut g = Graph::of("- one gray\n- two gray\n- three gray\n");
    let parts = vec![g.letters("one [gray]"), g.letters("two [gray]"), g.letters("three [gray]")];
    g.does(What::Type(Type { spot: g.spot("one gr|ay"), text: "e".into(), instead_of: None }));
    g.does(What::Erase(Erase { letters: g.letters("three g[r]ay") }));
    replaces(&mut g, parts, "grey");
    assert_eq!(g.text(), "- one greay\n- two grey\n- three gay\n");
    assert_eq!(g.told, [Told::NotReplaced { places: 2 }]);
}
