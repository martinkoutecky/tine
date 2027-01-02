use super::small::*;
use acts::*;
use page::print_of_page;

fn delete(graph: &Graph) -> What {
    let page = graph.pages.get(PAGE).unwrap();
    What::DeletePage(DeletePage { page: PAGE, print: print_of_page(page), called: None })
}

fn is_told() -> Told {
    Told::PageDeleted { name: "a".into() }
}

#[test]
fn the_page_goes_and_its_file() {
    let mut g = Graph::of("icon:: x\n\n- a\n\t- b\n- c\n");
    g.does(delete(&g));
    assert_eq!(g.text(), "");
    assert_eq!(g.pages.get(PAGE).unwrap().file, None);
    assert_eq!(g.told, [is_told()]);
    // by the name it had, not by that of its file
    let mut g = Graph::of("title:: T\n\n- a\n");
    g.does(delete(&g));
    assert_eq!(g.told, [Told::PageDeleted { name: "T".into() }]);
    // an empty one too
    let mut g = Graph::of("");
    g.does(delete(&g));
    assert_eq!(g.pages.get(PAGE).unwrap().file, None);
    assert_eq!(g.refuses(delete(&g)), Reason::NoFile(PAGE));
}

#[test]
fn it_goes_as_it_is_by_then() {
    let mut g = Graph::of("- a\n- b\n");
    let asked = delete(&g);
    g.does(What::Type(Type { spot: g.spot("b|"), text: "!".into(), instead_of: None }));
    let mut wish = g.wish(asked);
    g.takes(&wish);
    assert_eq!((g.text().as_str(), &g.told[..]), ("", &[Told::HadChanged { page: PAGE }, is_told()][..]));
    // a command that says what it expects is refused
    let mut g = Graph::of("- a\n- b\n");
    wish.expects = Expects::Page { page: PAGE, print: print_of_page(g.pages.get(PAGE).unwrap()) };
    g.does(What::Type(Type { spot: g.spot("b|"), text: "!".into(), instead_of: None }));
    assert_eq!(g.outcome(&wish), Outcome::Refused(Reason::PageChangedSince(PAGE)));
}

#[test]
fn links_to_its_blocks_lead_nowhere() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n- see ((A))\n"));
    g.and(OTHER, "pages/b.md", &with_ids("- also ((A))\n- and [[a]]\n"));
    g.does(delete(&g));
    assert_eq!(g.told, [is_told(), Told::LinksLeadNowhere { links: 1, ids: vec![A.into()] }]);
}

#[test]
fn a_window_leaves_acts_over_files_to_the_core() {
    let mut g = Graph::of("- a\n- b\n");
    g.and(OTHER, "pages/b.md", "- c\n");
    let to = rules::Place { page: OTHER, under: None, after: None };
    let moves = What::Move(Move { page: PAGE, blocks: vec![g.id("a")], to });
    for what in [delete(&g), moves] {
        let wish = g.wish(what);
        let world = World {
            stamps: None,
            pages: &g.pages,
            directory: None,
            settings: &g.settings,
            uses: None,
            gone: None,
            shut: &[],
            home: None,
        };
        assert_eq!(act(world, &wish), Outcome::NotHere);
    }
}

/// 04: "by the time you confirm, the file is gone, or the name leads to another file or to two. Nothing else is deleted, and you are told."
#[test]
fn refuses_when_a_second_file_claims_the_name_before_confirmation() {
    let mut g = Graph::of("- original\n");
    let called = g.directory.unmistakable(PAGE);
    let What::DeletePage(asked) = delete(&g) else { unreachable!() };
    let confirmed = What::DeletePage(DeletePage { called, ..asked });
    g.and(OTHER, "pages/b.md", "title:: a\n\n- rival\n");
    let wish = g.wish(confirmed);
    assert_eq!(g.outcome(&wish), Outcome::Refused(Reason::NotAsAsked));
    assert_eq!(g.text(), "- original\n");
    // whoever sees that there are two may have either deleted
    let What::DeletePage(asked) = delete(&g) else { unreachable!() };
    g.does(What::DeletePage(DeletePage { called: Some("a (pages/a.md)".into()), ..asked }));
    assert_eq!((g.text().as_str(), g.text_of(OTHER).as_str()), ("", "title:: a\n\n- rival\n"));
}
