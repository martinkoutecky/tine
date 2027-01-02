use super::small::*;
use acts::*;

fn at(at: NewAt) -> impl Fn(&Graph, &[&str]) -> What {
    move |g, lines| What::NewBlock(NewBlock { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect(), at })
}

#[test]
fn beside_and_under() {
    for (where_to, lines, after) in [
        (NewAt::Above, &["b"][..], "- a\n\t- |\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n"),
        (NewAt::Behind, &["b"], "- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n\t- |\n- d\n"),
        (NewAt::Behind, &["a"], "- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n- |\n- d\n"),
        (NewAt::Under, &["b"], "- a\n\t- b\n\t\t- c\n\t\t- |\n- d\n"),
        (NewAt::Under, &["d"], "- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n\t- |\n"),
        (NewAt::Above, &["a", "d"], "- |\n- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n"),
        (NewAt::Behind, &["a", "d"], "- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n- |\n"),
    ] {
        let mut g = Graph::of("- a\n\t- b\n\t  collapsed:: true\n\t\t- c\n- d\n");
        let what = at(where_to)(&g, lines);
        g.does(what);
        assert_eq!(g.with_cursor(), after, "{where_to:?} {lines:?}");
    }
}

#[test]
fn it_stays_in_view_in_a_section() {
    for (where_to, after) in [
        (NewAt::Above, "- a\n  collapsed:: true\n\t- |\n\t- b\n"),
        (NewAt::Behind, "- a\n  collapsed:: true\n\t- b\n\t- |\n"),
        (NewAt::Under, "- a\n  collapsed:: true\n\t- b\n\t- |\n"),
    ] {
        let mut g = Graph::of("- a\n  collapsed:: true\n\t- b\n");
        g.within = Some(g.id("a"));
        let what = at(where_to)(&g, &["a"]);
        g.does(what);
        assert_eq!(g.with_cursor(), after, "{where_to:?}");
    }
}
