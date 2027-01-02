use super::small::*;
use acts::*;

#[test]
fn deleting_what_was_seen() {
    let all = ["Paths", "gravel", "edging"];
    let mut g = Graph::of(BEDS);
    let mut wish = g.wish(What::Delete(Delete { page: PAGE, blocks: g.seen(&all), unseen: false }));
    wish.given.cursor = Cursor::Selects { page: PAGE, blocks: vec![g.id("Paths")] };
    g.takes(&wish);
    assert_eq!(g.text(), "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Plant\n- Shed\n");
    assert_eq!(g.cursor, Cursor::Selects { page: PAGE, blocks: vec![g.id("Plant")] });
    // somebody has changed one meanwhile: it stays, and what it is written under
    let mut g = Graph::of(BEDS);
    let blocks = g.seen(&all);
    g.does(What::Type(Type { spot: g.spot("edging|"), text: "!".into(), instead_of: None }));
    let (paths, edging) = (g.id("Paths"), g.id("edging!"));
    g.does(What::Delete(Delete { page: PAGE, blocks: blocks.clone(), unseen: false }));
    assert_eq!(g.text(), "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Paths\n\t\t- edging!\n\t- Plant\n- Shed\n");
    assert_eq!(g.told, [Told::Stayed { page: PAGE, blocks: vec![paths, edging] }]);
    // or written something new under it
    let mut g = Graph::of(BEDS);
    g.does(What::Enter(Enter { spot: g.spot("gravel|") }));
    g.does(What::Delete(Delete { page: PAGE, blocks, unseen: false }));
    assert_eq!(g.text(), "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Paths\n\t\t-\n\t- Plant\n- Shed\n");
}

#[test]
fn deleting_and_links() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n- see ((A)) ((A))\n- also ((A))\n"));
    g.does(What::Delete(Delete { page: PAGE, blocks: g.seen(&["a"]), unseen: false }));
    assert_eq!(g.told, [Told::LinksLeadNowhere { links: 2, ids: vec![A.into()] }]);
    assert_eq!(g.links_to(A), 2);
}

#[test]
fn whose_links_are_lost() {
    let told = |text: &str, what: &dyn Fn(&Graph) -> What| {
        let mut g = Graph::of(&with_ids(text));
        g.does(what(&g));
        g.told.clone()
    };
    let delete = |g: &Graph| What::Delete(Delete { page: PAGE, blocks: g.seen(&["a", "b"]), unseen: false });
    let blocks = "- a\n  id:: A\n\t- b\n\t  id:: B\n- see ((A)) ((B))\n";
    let ids = vec![A.min(B).into(), A.max(B).into()];
    assert_eq!(told(blocks, &delete), [Told::LinksLeadNowhere { links: 2, ids }], "one place refers to both");
    assert_eq!(
        told(blocks, &|g| What::Cut(Cut { page: PAGE, blocks: g.seen(&["a", "b"]), unseen: false })),
        [Told::LinksWait { links: 2 }]
    );
    // what goes along refers to nothing any more
    assert_eq!(
        told("- a\n  id:: A\n\t- b ((A))\n", &|g| What::Delete(Delete {
            page: PAGE,
            blocks: g.seen(&["a", &with_ids("b ((A))")]),
            unseen: false
        })),
        []
    );
    // another block has the same id, and the reference leads there from now on
    let two = "- a\n  id:: A\n- b\n- c\n  id:: A\n- see ((A))\n";
    assert_eq!(told(two, &delete), []);
}

/// He is told how many went that the window did not show, and only of those that went.
#[test]
fn what_went_unseen_is_told() {
    let gone = |cut: bool, all: &[&str], stays: bool| {
        let mut g = Graph::of("- a\n\t- b\n\t\t- c\n- d\n\t- e\n- f\n");
        let blocks = g.seen(all);
        if stays {
            g.does(What::Type(Type { spot: g.spot("e|"), text: "!".into(), instead_of: None }));
        }
        g.does(match cut {
            true => What::Cut(Cut { page: PAGE, blocks, unseen: true }),
            false => What::Delete(Delete { page: PAGE, blocks, unseen: true }),
        });
        g.told.iter().find(|t| matches!(t, Told::Went { .. })).cloned()
    };
    let went = |cut, under, several| Some(Told::Went { cut, under, several });
    assert_eq!(gone(false, &["a", "b", "c"], false), went(false, 2, false));
    assert_eq!(gone(true, &["a", "b", "c", "d", "e"], false), went(true, 3, true));
    assert_eq!(gone(true, &["a", "b", "c", "d", "e"], true), went(true, 2, false), "one stays with what is under it");
    assert_eq!(gone(false, &["d", "e"], true), None);
}
