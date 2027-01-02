use super::small::*;
use acts::*;
use page::State;

#[test]
fn the_key_goes_round() {
    let key = |text| state_after(text, |block| What::Cycle(Cycle { page: PAGE, blocks: vec![block] }));
    assert_eq!(["a", "TODO a", "DOING a", "DONE a"].map(key), ["TODO a", "DOING a", "DONE a", "a"]);
    assert_eq!(["LATER a", "NOW a", "WAITING a"].map(key), ["NOW a", "DONE a", "TODO a"]);
}

#[test]
fn several_blocks_at_once_each_from_its_own() {
    let all = |g: &Graph| g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect::<Vec<_>>();
    let before = "- a\n- TODO b\n- DOING c\n- d\n";
    let mut g = Graph::of(before);
    g.does(What::Cycle(Cycle { page: PAGE, blocks: all(&g)[..3].to_vec() }));
    let clock = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n";
    assert_eq!(g.text(), format!("- TODO a\n- DOING b\n{clock}- DONE c\n- d\n"));
    makes(
        before,
        |g| What::SetState(SetState { page: PAGE, blocks: all(g), state: Some(State::Waiting) }),
        "- WAITING a\n- WAITING b\n- WAITING c\n- WAITING d\n",
    );
    // more than the stamps of one block
    let many = "- a\n".repeat(100);
    let doing = |g: &Graph| What::SetState(SetState { page: PAGE, blocks: all(g), state: Some(State::Doing) });
    makes(&many, doing, &format!("- DOING a\n{clock}").repeat(100));
}
