use super::small::*;
use acts::*;

/// Chapter 04: a day keeps its date, and what stands there goes to a page he names.
#[test]
fn the_notes_of_a_day() {
    let mut g = Graph::at("journals/2026_07_07.md", "weather:: rain\n\n- one\n\t- two [[Jul 7th, 2026]]\n- three\n");
    g.and(OTHER, "pages/Trip.md", "- before\n");
    let what = || What::MoveNotes(MoveNotes { page: PAGE, to: OTHER });
    g.does(what());
    assert_eq!(g.text(), "weather:: rain\n\n- [[Trip]]\n");
    assert_eq!(g.text_of(OTHER), "- before\n- one\n\t- two [[Jul 7th, 2026]]\n- three\n");
    let mut g = Graph::at("journals/2026_07_07.md", "- weather:: rain\n- one\n");
    g.and(OTHER, "pages/Trip.md", "");
    g.does(what());
    assert_eq!(g.text(), "weather:: rain\n\n- [[Trip]]\n");
}
