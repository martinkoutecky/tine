use super::small::*;
use acts::*;
use page::{Day, Settings};

#[test]
fn a_day_is_called_as_the_graph_calls_it() {
    let link = |g: &Graph, day| What::LinkToDay(LinkToDay { spot: g.spot("see | soon"), day });
    let day = Day::new(2026, 10, 26);
    let mut g = Graph::of("- see  soon\n");
    g.does(link(&g, day));
    assert_eq!(g.with_cursor(), "- see [[Oct 26th, 2026]]| soon\n");
    let mut g = Graph::of("- see  soon\n");
    g.settings = Settings { day_title: "yyyy-MM-dd".into(), ..g.settings };
    g.does(link(&g, day));
    assert_eq!(g.text(), "- see [[2026-10-26]] soon\n");
}

#[test]
fn the_day_one_is_in() {
    let link = |g: &Graph| What::LinkToDay(LinkToDay { spot: g.spot("a|"), day: None });
    let mut g = Graph::at("journals/2026_10_26.md", "- a\n");
    g.does(link(&g));
    assert_eq!(g.text(), "- a[[Oct 26th, 2026]]\n");
    let mut g = Graph::of("- a\n");
    assert_eq!(g.refuses(link(&g)), Reason::NoDay);
}

/// The cursor may have gone on before the day was chosen: the link comes in one piece where it was opened (C4).
#[test]
fn one_has_typed_on_meanwhile() {
    let mut g = Graph::of("- see  soon\n");
    let opened = g.spot("see | soon");
    g.does(What::Type(Type { spot: opened, text: "or".into(), instead_of: None }));
    g.does(What::LinkToDay(LinkToDay { spot: opened, day: Day::new(2026, 10, 26) }));
    assert_eq!(g.text(), "- see [[Oct 26th, 2026]]or soon\n");
}
