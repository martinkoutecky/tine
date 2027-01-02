use super::small::*;
use acts::*;

fn indent(g: &Graph, lines: &[&str]) -> What {
    What::Indent(Indent { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect() })
}

#[test]
fn under_the_sister_above() {
    makes(
        BEDS,
        |g| indent(g, &["Plant"]),
        "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Paths\n\t\t- gravel\n\t\t- edging\n\t\t- Plant\n- Shed\n",
    );
    makes("- a\n- b\n- c\n\t- d\n", |g| indent(g, &["b", "c", "d"]), "- a\n\t- b\n\t- c\n\t\t- d\n");
    makes("- a\n  collapsed:: true\n\t- x\n- b\n", |g| indent(g, &["b"]), "- a\n\t- x\n\t- b\n");
    for first in ["Beds", "Dig"] {
        cannot(BEDS, |g| indent(g, &[first]), Reason::CannotGoThere);
    }
}
