//! Finishing a repeating task (06): `fixtures/dates/repeaters.json`, and every way of finishing.
use super::small::*;
use acts::*;
use page::{Day, Moment, State};

#[derive(serde::Deserialize)]
struct Case {
    workflow: String,
    local_time: String,
    action: String,
    before: String,
    after: String,
    record: Option<String>,
}

fn moment(text: &str) -> Moment {
    let n: Vec<u16> = text.split(['-', ' ', ':']).map(|n| n.parse().unwrap()).collect();
    let day = Day::new(n[0], n[1] as u8, n[2] as u8).unwrap();
    Moment { day, hour: n[3] as u8, minute: n[4] as u8, second: 0 }
}

/// A block's text as a page of this one block.
fn page_of(text: &str) -> String {
    format!("- {}\n", text.replace('\n', "\n  "))
}

#[test]
fn the_cases_of_the_fixture() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("../../../../fixtures/dates/repeaters.json")).unwrap();
    assert_eq!(cases.len(), 20);
    for case in cases {
        if case.action != "tick the box" {
            continue; // written by hand: typing, which no act looks at
        }
        let mut g = Graph::of(&page_of(&case.before));
        g.time = moment(&case.local_time);
        g.settings.later_now = case.workflow == "now";
        let block = g.id(case.before.lines().next().unwrap());
        g.does(What::Tick(Tick { page: PAGE, block }));
        let mut after = case.after;
        if let Some(record) = case.record {
            after.push_str(&format!("\n:LOGBOOK:\n{record}\n:END:"));
        }
        assert_eq!(g.text(), page_of(&after), "{}", case.before);
    }
}

#[test]
fn by_whatever_way_it_is_finished() {
    let before = "- DOING water\n  SCHEDULED: <2026-07-06 Mon .+1w>\n";
    let after = "- TODO water\n  SCHEDULED: <2026-07-14 Tue .+1w>\n  :LOGBOOK:\n  * State \"DONE\" from \"DOING\" [2026-07-07 Tue 14:30]\n  :END:\n";
    let block = |g: &Graph| g.id("DOING water");
    makes(before, |g| What::Tick(Tick { page: PAGE, block: block(g) }), after);
    makes(before, |g| What::Cycle(Cycle { page: PAGE, blocks: vec![block(g)] }), after);
    makes(before, |g| What::SetState(SetState { page: PAGE, blocks: vec![block(g)], state: Some(State::Done) }), after);
}

#[test]
fn the_record_keeps_what_it_had_and_the_clock_stops() {
    let before = "- DOING water\n  SCHEDULED: <2026-07-07 Tue +1d>\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:00:05]\n  :END:\n\t- tomatoes\n";
    let after = "- TODO water\n  SCHEDULED: <2026-07-08 Wed +1d>\n  :LOGBOOK:\n  * State \"DONE\" from \"DOING\" [2026-07-07 Tue 14:30]\n  CLOCK: [2026-07-07 Tue 14:00:05]--[2026-07-07 Tue 14:30:05] =>  00:30:00\n  :END:\n\t- tomatoes\n";
    makes(before, |g| What::Tick(Tick { page: PAGE, block: g.id("DOING water") }), after);
}

#[test]
fn a_closed_line_stays() {
    makes(
        "- TODO a\n  SCHEDULED: <2026-07-07 Tue +1d>\n  CLOSED: [2026-07-01 Wed]\n",
        |g| What::Tick(Tick { page: PAGE, block: g.id("TODO a") }),
        "- TODO a\n  SCHEDULED: <2026-07-08 Wed +1d>\n  CLOSED: [2026-07-01 Wed]\n  :LOGBOOK:\n  * State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\n  :END:\n",
    );
}

#[test]
fn hours_months_ends_org_and_what_else_stands_in_the_date() {
    let ticked = |date: &str| {
        let mut g = Graph::of(&format!("- TODO a\n  {date}\n"));
        let block = g.id("TODO a");
        g.does(What::Tick(Tick { page: PAGE, block }));
        g.text().lines().nth(1).unwrap().trim().to_owned()
    };
    // now: 2026-07-07 Tue 14:30
    for (before, after) in [
        ("DEADLINE: <2026-07-07 Tue 23:00 +2h>", "DEADLINE: <2026-07-08 Wed 01:00 +2h>"),
        ("DEADLINE: <2026-07-01 Wed 09:15 .+2h>", "DEADLINE: <2026-07-07 Tue 16:15 .+2h>"),
        ("DEADLINE: <2026-07-07 Tue 11:00 ++2h>", "DEADLINE: <2026-07-07 Tue 15:00 ++2h>"),
        ("SCHEDULED: <2027-01-31 Sun +1m>", "SCHEDULED: <2027-02-28 Sun +1m>"),
        ("SCHEDULED: <2026-05-31 Sun ++1m>", "SCHEDULED: <2026-07-31 Fri ++1m>"),
        ("SCHEDULED: <2028-02-29 Tue +1y>", "SCHEDULED: <2029-02-28 Wed +1y>"),
        ("DEADLINE: <2026-07-07 Tue 14:00-15:30 +1w>", "DEADLINE: <2026-07-14 Tue 14:00-15:30 +1w>"),
        ("DEADLINE: <2026-07-07 Tue 14:00-15:30 +2h>", "DEADLINE: <2026-07-07 Tue 16:00-17:30 +2h>"),
        ("DEADLINE: <2026-07-07 Tue +1w -3d>", "DEADLINE: <2026-07-14 Tue +1w -3d>"),
        ("DEADLINE: <2026-07-07 Tue 14:00 +1w -3d>", "DEADLINE: <2026-07-14 Tue 14:00 +1w -3d>"),
        ("SCHEDULED: <2026-07-07 Tue .+1w/2w>", "SCHEDULED: <2026-07-14 Tue .+1w/2w>"),
        ("SCHEDULED: <2026-07-07 Tue +1w> buy seeds", "SCHEDULED: <2026-07-14 Tue +1w> buy seeds"),
        (
            "SCHEDULED: <2026-07-07 Tue +1d> DEADLINE: <2026-07-09 Thu>",
            "SCHEDULED: <2026-07-08 Wed +1d> DEADLINE: <2026-07-09 Thu>",
        ),
    ] {
        assert_eq!(ticked(before), after, "{before}");
    }
    let mut g = Graph::at("pages/a.org", "* TODO a\nSCHEDULED: <2026-07-07 Tue +1w>\n");
    let block = g.id("TODO a");
    g.does(What::Tick(Tick { page: PAGE, block }));
    assert_eq!(
        g.text(),
        "* TODO a\nSCHEDULED: <2026-07-14 Tue +1w>\n:LOGBOOK:\n- State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\n:END:\n"
    );
}

#[test]
fn the_next_date_is_already_there() {
    for dates in [
        "SCHEDULED: <2026-07-09 Thu .+2d>",
        "DEADLINE: <2026-07-07 Tue 16:15 .+2h>",
        "SCHEDULED: <2026-07-14 Tue 09:00 .+1w> DEADLINE: <2026-08-07 Fri .+1m>",
    ] {
        makes(
            &page_of(&format!("DOING water\n{dates}")),
            |g| What::Tick(Tick { page: PAGE, block: g.id("DOING water") }),
            &page_of(&format!(
                "TODO water\n{dates}\n:LOGBOOK:\n* State \"DONE\" from \"DOING\" [2026-07-07 Tue 14:30]\n:END:"
            )),
        );
    }
    let mut g = Graph::at("pages/a.org", "* TODO a\nDEADLINE: <2026-08-07 Fri .+1m>\n");
    let block = g.id("TODO a");
    g.does(What::Tick(Tick { page: PAGE, block }));
    assert_eq!(
        g.text(),
        "* TODO a\nDEADLINE: <2026-08-07 Fri .+1m>\n:LOGBOOK:\n- State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\n:END:\n"
    );
}
