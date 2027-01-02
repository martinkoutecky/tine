use super::small::*;
use acts::*;

#[test]
fn a_typed_state_counts_when_the_block_is_left() {
    let mut g = Graph::of("- a\n");
    let block = g.id("a");
    g.does(What::Type(Type { spot: g.spot("|a"), text: "NOW ".into(), instead_of: None }));
    assert_eq!(g.text(), "- NOW a\n");
    g.does(What::Leave(Leave { page: PAGE, block, state: None, astray: 0 }));
    assert_eq!(g.text(), "- NOW a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n");
}

/// The key has started the clock while the cursor was there.
#[test]
fn a_clock_that_runs_is_not_started_again() {
    for (source, state) in [("- TODO a\n", Some(page::State::Todo)), ("- TODO a\n  more\n", None)] {
        let mut g = Graph::of(source);
        let block = g.pages.get(PAGE).unwrap().blocks().next().unwrap().id;
        g.does(What::Cycle(Cycle { page: PAGE, blocks: vec![block] }));
        let once = g.text();
        assert_eq!(once.matches("CLOCK:").count(), 1, "{once}");
        g.does(What::Leave(Leave { page: PAGE, block, state, astray: 0 }));
        assert_eq!(g.text(), once);
    }
}
