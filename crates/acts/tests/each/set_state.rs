use super::small::*;
use acts::*;
use page::State;

#[test]
fn tasks_and_their_hours() {
    let mut g = Graph::of("- a\n");
    let set = |g: &Graph, state| {
        What::SetState(SetState {
            page: PAGE,
            blocks: vec![g.pages.get(PAGE).unwrap().blocks().next().unwrap().id],
            state,
        })
    };
    g.does(set(&g, Some(State::Doing)));
    assert_eq!(g.text(), "- DOING a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n");
    g.time.hour = 15;
    let block = g.id("DOING a");
    g.does(What::Tick(Tick { page: PAGE, block }));
    assert_eq!(
        g.text(),
        "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:30:05] =>  01:00:00\n  :END:\n"
    );
    g.does(What::Tick(Tick { page: PAGE, block }));
    assert!(g.text().starts_with("- TODO a\n"));
    g.does(set(&g, None));
    assert!(g.text().starts_with("- a\n"));
}
