use super::small::*;
use acts::*;
use page::{Day, Moment, Span};

fn at(hour: u8, minute: u8, second: u8) -> Moment {
    Moment { day: Day::new(2026, 7, 7).unwrap(), hour, minute, second }
}
fn corrects(
    line: &'static str,
    old: (Moment, Option<Moment>),
    new: (Moment, Option<Moment>),
) -> impl Fn(&Graph) -> What {
    let span = |(from, to)| Span { from, to };
    move |g| What::Correct(Correct { page: PAGE, block: g.id(line), old: span(old), before: 0, new: span(new) })
}

/// 06: "Correct a wrong start or end time inside Tine; the duration follows."
#[test]
fn a_wrong_time_is_corrected_and_the_duration_follows() {
    let with = |second: &str| {
        format!(
            "- DONE a\n  :LOGBOOK:\n  CLOCK: {second}\n  CLOCK: [2026-07-07 Tue 09:00:00]--[2026-07-07 Tue 09:10:00] =>  00:10:00\n  :END:\n\t- b\n"
        )
    };
    makes(
        &with("[2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 23:30:05] =>  09:00:00"),
        corrects("DONE a", (at(14, 30, 5), Some(at(23, 30, 5))), (at(14, 30, 5), Some(at(15, 0, 5)))),
        &with("[2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:00:05] =>  00:30:00"),
    );
}

#[test]
fn a_line_keeps_its_form_and_what_stands_behind() {
    makes(
        "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30]--[2026-07-07 Tue 15:30] =>  01:00 at home\n  :END:\n",
        corrects("DONE a", (at(14, 30, 0), Some(at(15, 30, 0))), (at(14, 0, 0), Some(at(15, 30, 0)))),
        "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:00]--[2026-07-07 Tue 15:30] =>  01:30 at home\n  :END:\n",
    );
}

#[test]
fn one_that_runs_goes_on() {
    makes(
        "- DOING a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n",
        corrects("DOING a", (at(14, 30, 5), None), (at(13, 0, 0), Some(at(14, 0, 0)))),
        "- DOING a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 13:00:00]\n  :END:\n",
    );
}

#[test]
fn a_span_that_has_changed_since_stays() {
    let mut g = Graph::of(
        "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:30:05] =>  01:00:00\n  :END:\n",
    );
    let wish = corrects("DONE a", (at(14, 30, 5), None), (at(13, 0, 0), None))(&g);
    let before = g.text();
    assert_eq!(g.refuses(wish), Reason::ChangedSince(g.id("DONE a")));
    assert_eq!(g.text(), before);
}

/// 06: "entering 'doing' or 'now' starts the clock, leaving it in any way stops it... Correct a wrong start or end time inside Tine; the duration follows."
/// Q58 (3): "A span without an end in a task that is *not* being worked on now (written by another program, or two are open at once)
/// will never be ended by a change of state. There he can give the end himself."
#[test]
fn abandoned_open_clock_can_close_and_does_not_absorb_restarted_work() {
    let old = Moment { day: Day::new(2026, 7, 1).unwrap(), hour: 9, minute: 0, second: 0 };
    let closed = Moment { day: Day::new(2026, 7, 1).unwrap(), hour: 10, minute: 0, second: 0 };
    let before = "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-01 Wed 09:00:00]\n  :END:\n";

    // 1. Entering an end time on an abandoned open span of a DONE task must close that span.
    let mut g = Graph::of(before);
    g.does(corrects("DONE a", (old, None), (old, Some(closed)))(&g));
    let expected_closed =
        "- DONE a\n  :LOGBOOK:\n  CLOCK: [2026-07-01 Wed 09:00:00]--[2026-07-01 Wed 10:00:00] =>  01:00:00\n  :END:\n";
    let close_text = g.text();

    // 2. Restarting work days later must open and close a new span, not charge intervening days onto the abandoned span.
    let mut g = Graph::of(before);
    let block = g.id("DONE a");
    g.time = at(14, 30, 5);
    g.does(What::SetState(SetState { page: PAGE, blocks: vec![block], state: Some(page::State::Doing) }));
    g.time = at(15, 0, 5);
    g.does(What::SetState(SetState { page: PAGE, blocks: vec![block], state: Some(page::State::Done) }));
    let restart_text = g.text();

    assert_eq!(close_text, expected_closed, "abandoned open CLOCK on DONE task must accept an end time");
    assert!(
        restart_text.contains("CLOCK: [2026-07-01 Wed 09:00:00]\n")
            && restart_text.contains("CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:00:05] =>  00:30:00\n"),
        "restarting work must start a fresh span instead of closing the abandoned one with bogus days:\n{restart_text}"
    );
}
