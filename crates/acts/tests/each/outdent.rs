use super::small::*;
use acts::*;

fn outdent(g: &Graph, lines: &[&str]) -> What {
    What::Outdent(Outdent { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect() })
}

#[test]
fn behind_the_parent() {
    makes(
        BEDS,
        |g| outdent(g, &["Paths"]),
        "- Beds\n\t- Dig\n\t  depth:: 30\n- Paths\n\t- gravel\n\t- edging\n\t- Plant\n- Shed\n",
    );
    makes("- a\n\t- b\n\t- c\n\t- d\n", |g| outdent(g, &["b", "c"]), "- a\n- b\n- c\n\t- d\n");
    cannot(BEDS, |g| outdent(g, &["Shed"]), Reason::CannotGoThere);
}

#[test]
fn the_sisters_that_follow_may_stay() {
    let mut g = Graph::of(BEDS);
    g.settings.logical_outdenting = true;
    g.does(outdent(&g, &["Paths"]));
    assert_eq!(g.text(), "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Plant\n- Paths\n\t- gravel\n\t- edging\n- Shed\n");
}
