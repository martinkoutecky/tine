//! What holds for every act.
use super::small::*;
use acts::*;

#[test]
fn what_is_expected_must_be_so() {
    let mut g = Graph::of("- a\n- b\n");
    let (seen, print) = (g.seen(&["a"]), page::print_of_page(g.pages.get(PAGE).unwrap()));
    let mut wish = g.wish(What::Erase(Erase { letters: g.letters("[b]") }));
    wish.expects = Expects::Words { page: PAGE, blocks: seen };
    let mut other = g.wish(What::Erase(Erase { letters: g.letters("[b]") }));
    other.expects = Expects::Page { page: PAGE, print };
    assert!(matches!(g.outcome(&wish), Outcome::Edited(_)) && matches!(g.outcome(&other), Outcome::Edited(_)));
    let block = g.id("a");
    g.does(What::Type(Type { spot: g.spot("a|"), text: "!".into(), instead_of: None }));
    assert_eq!(g.outcome(&wish), Outcome::Refused(Reason::ChangedSince(block)));
    assert_eq!(g.outcome(&other), Outcome::Refused(Reason::PageChangedSince(PAGE)));
}
