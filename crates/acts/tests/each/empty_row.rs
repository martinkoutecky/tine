//! The empty row under the blocks of a page, whose block never was (W7): an act that puts something in makes it, as a letter
//! does (R5), and what is typed next comes behind it; one that takes something off does nothing there.
use super::small::*;
use acts::*;
use page::{DateKind, Day, Heading, Priority, State, When};
use rules::{BlockId, Spot, Stamp, apply};

const ROW: BlockId = BlockId(Stamp::new(9, 0));

fn after(before: &str, what: What) -> String {
    let mut g = Graph::of(before);
    let mut wish = g.wish(what);
    let there = Cursor::At(Spot { page: PAGE, block: ROW, behind: None });
    wish.given.cursor = there.clone();
    g.takes(&wish);
    if g.cursor == Cursor::Stays {
        g.cursor = there;
    }
    if g.text() == before { g.text() } else { g.with_cursor() }
}

#[test]
fn what_puts_something_in_makes_the_block() {
    let blocks = || vec![ROW];
    let state = |state| What::SetState(SetState { page: PAGE, blocks: blocks(), state });
    let heading = |heading| What::SetHeading(SetHeading { page: PAGE, blocks: blocks(), heading });
    let priority = |priority| What::SetPriority(SetPriority { page: PAGE, blocks: blocks(), priority });
    let day = When { day: Day::new(2026, 12, 30).unwrap(), time: None, repeat: None };
    let date = SetDate { page: PAGE, blocks: blocks(), which: DateKind::Scheduled, to: NewDate::When(day) };
    for before in ["", "- a\n\t- b\n"] {
        for (what, made) in [
            (state(Some(State::Todo)), "- TODO |\n"),
            (What::Cycle(Cycle { page: PAGE, blocks: blocks() }), "- TODO |\n"),
            (heading(Some(Heading::Level(1))), "- # |\n"),
            (priority(Some(Priority::A)), "- [#A] |\n"),
            (What::SetDate(date.clone()), "- |\n  SCHEDULED: <2026-12-30 Wed>\n"),
        ] {
            assert_eq!(after(before, what), format!("{before}{made}"));
        }
        for what in [state(None), heading(None)] {
            assert_eq!(after(before, what), before);
        }
    }
}

/// Undo takes the block away, and the cursor is in the empty row again.
#[test]
fn after_undo_it_can_be_done_again() {
    for before in ["", "- a\n"] {
        let mut g = Graph::of(before);
        let begun = g.pages.clone();
        let there = Cursor::At(Spot { page: PAGE, block: ROW, behind: None });
        let todo = SetState { page: PAGE, blocks: vec![ROW], state: Some(State::Todo) };
        let mut wish = g.wish(What::SetState(todo.clone()));
        wish.given.cursor = there.clone();
        let Outcome::Edited(done) = g.outcome(&wish) else { panic!() };
        let after = apply(&begun, &done.edit);
        g.pages = apply(&after, &Back::of(&begun, &done.edit).reverse(&after));
        assert_eq!(g.text(), before);
        let mut again = g.wish(What::SetState(todo));
        // a block that is gone and has no cursor stays gone
        let Outcome::Edited(nothing) = g.outcome(&again) else { panic!() };
        assert!(nothing.edit.is_empty());
        again.given.cursor = there;
        g.takes(&again);
        assert_eq!(g.text(), format!("{before}- TODO \n"));
    }
}

/// Enter has only broken a line, or its new block has been led elsewhere: what is wished for that block makes no second one.
#[test]
fn a_block_that_became_part_of_another_is_none() {
    let mut g = Graph::of("- ```\n  ab\n  ```\n");
    let block = g.pages.get(PAGE).unwrap().blocks().next().unwrap();
    let spot = Spot { page: PAGE, block: block.id, behind: block.behind(5) };
    let enter = g.wish(What::Enter(Enter { spot }));
    let new = BlockId(enter.given.stamps.first);
    g.takes(&enter);
    let before = g.text();
    let mut wish = g.wish(What::SetState(SetState { page: PAGE, blocks: vec![new], state: Some(State::Todo) }));
    wish.given.cursor = Cursor::At(Spot { page: PAGE, block: new, behind: None });
    g.takes(&wish);
    assert_eq!(g.text(), before);
}
