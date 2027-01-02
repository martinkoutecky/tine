//! Unfinished tasks go on to today (06, S060). Today is the 7th of July 2026.
use super::back::there_and_back;
use super::small::*;
use acts::*;
use page::Kind;
use rules::{PageId, Stamp};

const TODAY: &str = "journals/2026_07_07.md";
const FIFTH: &str = "journals/2026_07_05.md";
const SECOND: PageId = PageId(Stamp::new(0, 3));

fn carry(from: FromDays) -> What {
    What::Carry(Carry { from, with_outline: false, under_heading: false })
}
fn with_outline() -> What {
    What::Carry(Carry { from: FromDays::Page(OTHER), with_outline: true, under_heading: false })
}
fn under_heading(from: FromDays) -> What {
    What::Carry(Carry { from, with_outline: false, under_heading: true })
}
fn days(today: &str, before: &str) -> Graph {
    let mut g = Graph::at(TODAY, today);
    g.and(OTHER, FIFTH, before);
    g
}
fn came(tasks: u32) -> Vec<Told> {
    vec![Told::Carried { tasks, to: "Jul 7th, 2026".into(), none_on: None }]
}
/// Today and the 5th, after the wish.
fn after(today: &str, before: &str, what: What, tasks: u32) -> [String; 2] {
    let mut g = days(today, before);
    g.does(what);
    assert_eq!(g.told, came(tasks), "{before:?}");
    [g.text(), g.text_of(OTHER)]
}

#[test]
fn each_task_goes_with_all_that_is_its_own() {
    let before = format!(
        "- done with\n- TODO call\n  SCHEDULED: <2026-07-09 Thu>\n  id:: {A}\n  :LOGBOOK:\n  CLOCK: [2026-07-05 Sun 10:00:00]--[2026-07-05 Sun 10:30:00] =>  00:30:00\n  :END:\n\t- number\n\t- DONE look it up\n- DONE wash\n- CANCELLED iron\n- WAITING for Jan\n"
    );
    let [now, then] = after("- written\n", &before, carry(FromDays::Page(OTHER)), 2);
    assert_eq!(then, "- done with\n- DONE wash\n- CANCELLED iron\n");
    let task = before.split_once("- done with\n").unwrap().1.split_once("- DONE wash").unwrap().0;
    assert_eq!(now, format!("- written\n{task}- WAITING for Jan\n"));
}

#[test]
fn alone_it_leaves_what_stands_over_it() {
    let before =
        "- Garden\n  p:: 1\n\t- TODO dig\n\t\t- deep\n\t- TODO water\n- Kitchen\n\t- DONE wash\n\t\t- TODO dry\n";
    let [now, then] = after("", before, carry(FromDays::Page(OTHER)), 3);
    assert_eq!(now, "- TODO dig\n\t- deep\n- TODO water\n- TODO dry\n");
    assert_eq!(then, "- Garden\n  p:: 1\n- Kitchen\n\t- DONE wash\n");
}

#[test]
fn with_its_outline_it_brings_what_stands_over_it() {
    let table = [
        // nothing else stays under it: it goes itself, with its lines
        (
            "- Garden\n  p:: 1\n\t- TODO dig\n\t\t- deep\n\t\t-\n",
            "- Garden\n  p:: 1\n\t- TODO dig\n\t\t- deep\n\t\t-\n",
            "",
        ),
        // something stays: its words stand once more
        (
            "- [#A] Garden and\n  more\n  p:: 1\n\t- TODO dig\n\t- DONE plant\n\t- Beds\n\t\t- TODO rake\n",
            "- Garden and\n\t- TODO dig\n\t- Beds\n\t\t- TODO rake\n",
            "- [#A] Garden and\n  more\n  p:: 1\n\t- DONE plant\n",
        ),
        // what is finished stays where it was finished
        ("- DONE wash\n\t- TODO dry\n", "- wash\n\t- TODO dry\n", "- DONE wash\n"),
        ("- ```\n  a\n  ```\n\t- TODO run\n\t- b\n", "- ```\n  a\n  ```\n\t- TODO run\n", "- ```\n  a\n  ```\n\t- b\n"),
        // without a word it has nothing to bring
        ("- x\n-\n\t- TODO dry\n", "- TODO dry\n", "- x\n-\n"),
    ];
    for (before, now, then) in table {
        assert_eq!(after("", before, with_outline(), now.matches("TODO").count() as u32), [now, then], "{before:?}");
    }
}

#[test]
fn a_template_is_no_task() {
    let before = "- Day\n  template:: daily\n\t- TODO weigh in\n- TODO call\n";
    let [now, then] = after("", before, with_outline(), 1);
    assert_eq!((&*now, &*then), ("- TODO call\n", "- Day\n  template:: daily\n\t- TODO weigh in\n"));
}

#[test]
fn the_heading_is_there_once_and_leaves_no_empty_one() {
    let mut g = days("- a\n- \n", "- TODO call\n");
    g.and(SECOND, "journals/2026_07_02.md", "- ## Carried over\n\t- TODO write\n- old\n");
    g.does(under_heading(FromDays::Page(OTHER)));
    assert_eq!(g.text(), "- a\n- ## Carried over\n\t- TODO call\n-\n");
    g.does(under_heading(FromDays::Page(SECOND)));
    assert_eq!(g.text(), "- a\n- ## Carried over\n\t- TODO call\n\t- TODO write\n-\n");
    assert_eq!(g.text_of(SECOND), "- old\n");
}

#[test]
fn which_days_are_meant() {
    let graph = || {
        let mut g = Graph::at(TODAY, "- TODO of today\n");
        g.and(OTHER, "journals/2026_07_06.md", "- \n");
        g.and(SECOND, FIFTH, "- TODO b\n");
        g.and(PageId(Stamp::new(0, 4)), "journals/2026_07_01.md", "- TODO a\n");
        g.and(PageId(Stamp::new(0, 5)), "journals/2026_07_08.md", "- TODO of tomorrow\n");
        g.and(PageId(Stamp::new(0, 6)), "pages/x.md", "- TODO of no day\n");
        g
    };
    for (from, tasks, now) in [
        (FromDays::LastWithNotes, 1, "- TODO of today\n- TODO b\n"),
        (FromDays::Last(1), 0, "- TODO of today\n"),
        (FromDays::Last(5), 1, "- TODO of today\n- TODO b\n"),
        (FromDays::Last(6), 2, "- TODO of today\n- TODO a\n- TODO b\n"),
        (FromDays::Last(u32::MAX), 2, "- TODO of today\n- TODO a\n- TODO b\n"),
    ] {
        let mut g = graph();
        g.does(carry(from));
        assert_eq!((g.told.clone(), &*g.text()), (came(tasks), now), "{from:?}");
    }
    // however long ago it was
    let mut g = Graph::at(TODAY, "");
    g.and(OTHER, "journals/1999_12_31.md", "- TODO old\n");
    g.does(carry(FromDays::LastWithNotes));
    assert_eq!(g.text(), "- TODO old\n");
    for page in [PAGE, PageId(Stamp::new(0, 5)), PageId(Stamp::new(0, 6))] {
        assert_eq!(graph().refuses(carry(FromDays::Page(page))), Reason::NoDay);
    }
}

#[test]
fn a_day_that_cannot_be_changed_keeps_its_tasks() {
    let mut g = days("", "- TODO b\n");
    g.and(SECOND, "journals/2026_07_02.md", "- TODO a\n");
    let wish = g.wish(carry(FromDays::Last(7)));
    let shut = [(OTHER, Reason::CannotWrite(OTHER, "journals/2026_07_05.md".into()))];
    let world = World {
        stamps: None,
        pages: &g.pages,
        directory: Some(&g.directory),
        settings: &g.settings,
        uses: None,
        gone: None,
        shut: &shut,
        home: None,
    };
    let Outcome::Edited(done) = act(world, &wish) else { panic!() };
    g.make(done);
    assert_eq!([g.text(), g.text_of(OTHER), g.text_of(SECOND)], ["- TODO a\n", "- TODO b\n", ""]);
    let stayed = Told::TasksStayed {
        days: vec![DayStayed {
            name: "Jul 5th, 2026".into(),
            why: Reason::CannotWrite(OTHER, "journals/2026_07_05.md".into()),
        }],
    };
    assert_eq!(g.told, [came(1), vec![stayed]].concat());
}

/// Without the task the next block would be read as the properties of the page: an empty row stands above it.
#[test]
fn a_day_says_the_same_without_them() {
    let mut g = days("", "- TODO b\n- p:: 1\n");
    g.and(SECOND, "journals/2026_07_02.md", "- TODO a\n");
    g.does(carry(FromDays::Last(7)));
    assert_eq!([g.text(), g.text_of(OTHER), g.text_of(SECOND)], ["- TODO a\n- TODO b\n", "-\n- p:: 1\n", ""]);
}

#[test]
fn from_a_markdown_day_to_an_org_day() {
    let mut g = Graph::at("journals/2026_07_07.org", "* x\n");
    g.and(OTHER, FIFTH, "- *Garden*\n\t- TODO *dig*\n\t  c:: 1\n\t- y\n");
    let wish = g.wish(What::Carry(Carry { from: FromDays::Page(OTHER), with_outline: true, under_heading: true }));
    there_and_back(&g.pages, &g.directory, &g.settings, &wish);
    g.takes(&wish);
    let heading = page::heading_of_carried(Kind::Org);
    assert_eq!(g.text(), format!("* x\n* {heading}\n** /Garden/\n*** TODO /dig/\n:PROPERTIES:\n:c: 1\n:END:\n"));
    assert_eq!(g.text_of(OTHER), "- *Garden*\n\t- y\n");
}

/// Whatever was done with the heading since, it is that one: folded, or with an id for a link.
#[test]
fn a_heading_that_was_folded_or_linked_to_is_known_again() {
    let and_heading = What::Carry(Carry { from: FromDays::Page(OTHER), with_outline: true, under_heading: true });
    for line in ["collapsed:: true", "id:: 65f0c1a2-0000-4000-8000-000000000001"] {
        let mut g = days(&format!("- ## Carried over\n  {line}\n\t- TODO a\n"), "- TODO b\n");
        g.does(and_heading.clone());
        let line = if line.starts_with("id") { format!("  {line}\n") } else { String::new() };
        assert_eq!(g.text(), format!("- ## Carried over\n{line}\t- TODO a\n\t- TODO b\n"));
    }
    let mut g = days("", "- ## Carried over\n  collapsed:: true\n\t- TODO a\n- x\n");
    g.does(and_heading.clone());
    assert_eq!((&*g.text(), &*g.text_of(OTHER)), ("- ## Carried over\n\t- TODO a\n", "- x\n"));
    // links may lead to one with an id
    let old = "- ## Carried over\n  id:: 65f0c1a2-0000-4000-8000-000000000001\n";
    let mut g = days("", &format!("{old}\t- TODO a\n"));
    g.does(and_heading);
    assert_eq!((&*g.text(), &*g.text_of(OTHER)), ("- ## Carried over\n\t- TODO a\n", old));
}

/// Only what lies over a task: the folds under it are the user's.
#[test]
fn what_is_folded_over_a_task_comes_open() {
    let before =
        "- a\n  collapsed:: true\n\t- b\n\t  collapsed:: true\n\t\t- TODO c\n\t\t  collapsed:: true\n\t\t\t- TODO d\n";
    let [now, then] = after("", before, with_outline(), 2);
    assert_eq!(now, "- a\n\t- b\n\t\t- TODO c\n\t\t  collapsed:: true\n\t\t\t- TODO d\n");
    assert_eq!(then, "");
}

/// Between groups of tasks he puts them on purpose (Q-CARRY-OUTLINE).
#[test]
fn empty_bullets_stay_where_they_are() {
    let table = [
        // beside tasks, also if two then stand next to each other
        ("- TODO a\n-\n- TODO b\n-\n- TODO c\n", "- TODO a\n- TODO b\n- TODO c\n", "-\n-\n"),
        // under words that would go else
        ("- Garden\n\t- TODO dig\n\t-\n\t- TODO rake\n", "- Garden\n\t- TODO dig\n\t- TODO rake\n", "- Garden\n\t-\n"),
        ("- a\n\t- b\n\t\t- TODO c\n\t-\n", "- a\n\t- b\n\t\t- TODO c\n", "- a\n\t-\n"),
        // over a task: what was under it comes under the next words above, or alone
        ("- Garden\n\t-\n\t\t- TODO dig\n", "- Garden\n\t- TODO dig\n", "- Garden\n\t-\n"),
        ("-\n\t- TODO dig\n\t-\n", "- TODO dig\n", "-\n\t-\n"),
        ("-\n\t- Beds\n\t\t- TODO rake\n", "- Beds\n\t- TODO rake\n", "-\n"),
    ];
    for (before, now, then) in table {
        let tasks = now.matches("TODO").count() as u32;
        assert_eq!(after("", before, with_outline(), tasks), [now, then], "{before:?}");
        let [_, then] = after("", before, carry(FromDays::Page(OTHER)), tasks);
        let words =
            |text: &str| text.lines().filter(|l| !l.contains("TODO")).map(|l| format!("{l}\n")).collect::<String>();
        assert_eq!(then, words(before), "alone: {before:?}");
    }
}

/// Else he does not learn why the older ones did not come.
#[test]
fn where_nothing_was_the_day_is_named() {
    let said = |from| {
        let mut g = days("", "- x\n");
        g.and(SECOND, "journals/2026_07_02.md", "- TODO a\n");
        g.does(carry(from));
        g.told
    };
    let none =
        |on: Option<&str>| vec![Told::Carried { tasks: 0, to: "Jul 7th, 2026".into(), none_on: on.map(str::to_owned) }];
    assert_eq!(said(FromDays::LastWithNotes), none(Some("Jul 5th, 2026")));
    assert_eq!(said(FromDays::Page(OTHER)), none(Some("Jul 5th, 2026")));
    assert_eq!(said(FromDays::Last(3)), none(None));
    assert_eq!(said(FromDays::Last(7)), came(1));
}

/// What he has written into it is his, and so is an empty bullet under it.
#[test]
fn a_heading_that_got_something_of_his_stays() {
    let and_heading = What::Carry(Carry { from: FromDays::Page(OTHER), with_outline: true, under_heading: true });
    for left in [
        "- ## Carried over\n  p:: 1\n",
        "- ## Carried over\n  DEADLINE: <2026-07-09 Thu>\n",
        "- ## Carried over\n\t-\n",
    ] {
        let mut g = days("", &format!("{left}\t- TODO a\n"));
        g.does(and_heading.clone());
        assert_eq!(g.text_of(OTHER), left);
        assert_eq!(g.text().matches("Carried over\n").count(), 1, "{}", g.text());
    }
}
