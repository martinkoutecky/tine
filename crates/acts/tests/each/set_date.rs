use super::small::*;
use acts::*;
use page::{CountedFrom, DateKind, Day, Repeat, Time, Unit, When};

fn on(day: u8) -> When {
    When { day: Day::new(2026, 12, day).unwrap(), time: None, repeat: None }
}

fn set(line: &'static str, which: DateKind, when: Option<When>) -> impl Fn(&Graph) -> What {
    move |g| {
        What::SetDate(SetDate {
            page: PAGE,
            blocks: vec![g.id(line)],
            which,
            to: when.map_or(NewDate::Off, NewDate::When),
        })
    }
}

#[test]
fn a_date_is_set_changed_and_taken_off() {
    use DateKind::{Deadline, Scheduled};
    let fence = "- TODO Paint the fence\n  area:: garden\n\t- posts\n";
    makes(
        fence,
        set("TODO Paint the fence", Scheduled, Some(on(12))),
        "- TODO Paint the fence\n  SCHEDULED: <2026-12-12 Sat>\n  area:: garden\n\t- posts\n",
    );
    let five = Time { hour: 17, minute: 0 };
    let monthly = Repeat { from: CountedFrom::Planned, every: 1, unit: Unit::Month };
    makes(
        "- a\n  SCHEDULED: <2026-12-12 Sat>\n",
        set("a", Deadline, Some(When { time: Some(five), repeat: Some(monthly), ..on(19) })),
        "- a\n  SCHEDULED: <2026-12-12 Sat>\n  DEADLINE: <2026-12-19 Sat 17:00 +1m>\n",
    );
    makes(
        "- a\n  SCHEDULED: <2026-12-12 Sat>\n  b\n",
        set("a", Scheduled, Some(on(13))),
        "- a\n  SCHEDULED: <2026-12-13 Sun>\n  b\n",
    );
    makes("- a\n  SCHEDULED: <2026-12-12 Sat>\n  b\n", set("a", Scheduled, None), "- a\n  b\n");
    makes("- a\n", set("a", Scheduled, None), "- a\n");
}

#[test]
fn in_org_too() {
    let mut g = Graph::at("pages/a.org", "* TODO a\n:PROPERTIES:\n:area: garden\n:END:\n");
    g.does(set("TODO a", DateKind::Scheduled, Some(on(12)))(&g));
    assert_eq!(g.text(), "* TODO a\nSCHEDULED: <2026-12-12 Sat>\n:PROPERTIES:\n:area: garden\n:END:\n");
}

/// S158: the calendar stood open for a while.
#[test]
fn it_goes_to_its_block_or_nowhere() {
    let mut g = Graph::of("- TODO pay\n- next\n");
    let wish = set("TODO pay", DateKind::Scheduled, Some(on(12)))(&g);
    let spot = g.spot("TODO pay|");
    g.does(What::Type(Type { spot, text: " rent to Vera".to_owned(), instead_of: None }));
    g.does(wish.clone());
    assert_eq!(g.text(), "- TODO pay rent to Vera\n  SCHEDULED: <2026-12-12 Sat>\n- next\n");
    let block = g.id("TODO pay rent to Vera");
    g.does(What::Delete(Delete { page: PAGE, blocks: g.seen(&["TODO pay rent to Vera"]), unseen: false }));
    assert_eq!(g.refuses(wish), Reason::ChangedSince(block));
    assert_eq!(g.text(), "- next\n");
}

/// Q37: moving several tasks to Friday. Each keeps its own time and repetition, and it is one step.
#[test]
fn a_day_for_several_blocks() {
    let mut g =
        Graph::of("- a\n  SCHEDULED: <2026-12-12 Sat 09:00 +1w>\n- b\n\t- c\n\t  DEADLINE: <2026-12-13 Sun>\n- d\n");
    let blocks = vec![g.id("a"), g.id("b"), g.id("d")];
    let wish = |to| What::SetDate(SetDate { page: PAGE, blocks: blocks.clone(), which: DateKind::Scheduled, to });
    g.does(wish(NewDate::Day(Day::new(2026, 12, 18).unwrap())));
    let friday = "SCHEDULED: <2026-12-18 Fri>";
    let wanted = format!(
        "- a\n  SCHEDULED: <2026-12-18 Fri 09:00 +1w>\n- b\n  {friday}\n\t- c\n\t  DEADLINE: <2026-12-13 Sun>\n- d\n  {friday}\n"
    );
    assert_eq!(g.text(), wanted);
    g.does(wish(NewDate::Off));
    assert_eq!(g.text(), "- a\n- b\n\t- c\n\t  DEADLINE: <2026-12-13 Sun>\n- d\n");
}

/// A first line that is nothing but a date is only text (06), and the new date takes its place. With a word of the user's in it
/// it stays.
#[test]
fn a_first_line_that_begins_like_a_date() {
    for (first, stays) in [
        ("SCHEDULED: <2026-07-07 Tue>", false),
        ("SCHEDULED: <2026-07-07 Tue 09:00 .+1w -3d>", false),
        ("SCHEDULED: ask Sam about <budget>", true),
        ("SCHEDULED: <2026-07-07 Tue> ask <Sam>", true),
        ("SCHEDULED: <2026-07-07 ask Sam>", true),
        ("SCHEDULED: <ask Sam>", true),
    ] {
        let mut g = Graph::of(&format!("- {first}\n- next\n"));
        g.does(set(first, DateKind::Scheduled, Some(on(12)))(&g));
        assert_eq!(g.text().contains(first), stays, "{first}: {}", g.text());
        assert!(g.text().contains("  SCHEDULED: <2026-12-12 Sat>\n"), "{}", g.text());
    }
}
