//! The conditions that no reader writes yet, by the form itself: surroundings, links between pages, comparisons.
use super::{Asking, Device, Staying};
use crate::Clock;
use crate::lens::Lens;
use crate::lists::Lists;
use crate::walk::Stop;
use crate::web::Ground;
use page::{DateKind, Day, Directory, Kind, Moment, Settings, Snapshot, State, card_of, read};
use queries::Condition::{All, Any, Is, Not, Some as One};
use queries::{Around, Compared, Condition, Fact, Query, Way, Worth};
use rules::{Page, PageId, Pages, Stamps};
use std::sync::Arc;

const NOTES: [(&str, &str); 6] = [
    (
        "pages/Notes.md",
        "kind:: list\n\n- project [[Garden]]\n\t- TODO budget #money\n\t\t- cost:: 120\n\t\t- cost:: twelve\n\t- plain\n- DONE lone\n  cost:: 5.0\n",
    ),
    ("pages/Garden.md", "alias:: Plot\ntags:: place, #green\nrating:: 4\n\n- see [[Shed]] and [[Garden]]\n"),
    ("pages/Shed.md", "rating:: 2\n\n- [[Tools]]\n- TODO paint\n"),
    ("pages/Tools.md", "- back to [[Plot]]\n"),
    ("pages/Shed___Tools___Saw.md", "- on [[Dec 12th, 2026]]\n  when:: [[Dec 1st, 2026]], [[Dec 24th, 2026]]\n"),
    ("journals/2026_12_09.md", "- due:: 2026-12-11 14:30\n- due:: soon\n- tags:: Money\n"),
];

fn graph() -> Snapshot {
    let settings = Settings::default();
    let mut directory = Directory::new(&settings);
    let (mut pages, mut stamps) = (Pages::default(), Stamps::of(1));
    for (path, text) in NOTES {
        let kind = Kind::of(path).unwrap();
        let row = page::on_page(&read(text.as_bytes(), kind, &mut stamps).row, kind, page::Quiet::USUAL);
        let page = Page::of(PageId(stamps.one()), directory.name_of_file(path), path, row);
        directory.read(&page, card_of(&page));
        pages.put(Arc::new(page));
    }
    let settings = Arc::new(settings);
    Snapshot {
        revision: 1,
        pages,
        directory: Arc::new(directory),
        settings,
        settings_broken: false,
        reading: false,
        not_read: vec![],
    }
}

fn day(day: u8) -> Day {
    Day::new(2026, 12, day).unwrap()
}

/// The first lines of the blocks, or the names of the pages.
fn found(of_blocks: bool, what: Condition) -> Vec<String> {
    let graph = &graph();
    let now = Moment { day: day(10), hour: 9, minute: 30, second: 0 };
    let clock = Clock { now, since_1970: |at| i64::from(at.day.day) };
    let stop = &Stop::when_all(std::iter::empty());
    let mut lists = Lists::default();
    assert!(lists.follow(graph, stop) && lists.follow_heads(graph, stop, &mut |_| {}));
    let query = Query {
        of_blocks,
        what: Some(what),
        order: vec![],
        sample: None,
        shown: Default::default(),
        each_alone: false,
        left_out: vec![],
    };
    let sieve = Asking::sieve(
        &query,
        &Ground::new(graph, &lists, Device { clock, by_sound: false }, None, stop, None, &mut |_| {}),
    )
    .unwrap();
    let asking = Asking {
        plan: Default::default(),
        seen: vec![],
        stays: Staying::default(),
        query,
        sieve,
        words: None,
        within: None,
        by_sound: false,
        longest: super::LONGEST,
        draw: 0,
        turns: Default::default(),
        held: Default::default(),
    };
    if !of_blocks {
        return asking.pages(graph, &lists, &Default::default()).into_iter().map(|n| n.name).collect();
    }
    let on_page = |page: &Arc<Page>| {
        let mut lens = Lens::new(page, graph, &lists.heads, stop).unwrap();
        let mut found = Vec::new();
        for at in asking.on_page(&mut lens, &Default::default()) {
            found.extend(std::iter::once(at.block).chain(at.inside));
        }
        let first = |id| page.block(id).unwrap().text().lines().next().unwrap().to_owned();
        found.into_iter().map(first).collect::<Vec<_>>()
    };
    lists.in_order(graph).flat_map(on_page).collect()
}

fn blocks(what: Condition, wanted: &[&str]) {
    assert_eq!(found(true, what.clone()), wanted, "{what:?}");
}
fn pages(what: Condition, wanted: &[&str]) {
    assert_eq!(found(false, what.clone()), wanted, "{what:?}");
}

fn some(around: Around, what: Condition) -> Condition {
    One(around, Box::new(what))
}
fn not(what: Condition) -> Condition {
    Not(Box::new(what))
}
fn holds(text: &str) -> Condition {
    Is(Fact::Holds(text.into()))
}
fn named(name: &str) -> Condition {
    Is(Fact::Name(Compared::Is(name.into())))
}
fn todo() -> Condition {
    Is(Fact::State(vec![State::Todo]))
}

#[test]
fn what_stands_round_a_block() {
    use Around::{Above, Below, Children, Parent};
    blocks(some(Children, holds("budget")), &["project [[Garden]]"]);
    blocks(some(Parent, holds("budget")), &["cost:: 120", "cost:: twelve"]);
    blocks(some(Above, holds("project")), &["TODO budget #money", "cost:: 120", "cost:: twelve", "plain"]);
    blocks(some(Below, holds("twelve")), &["project [[Garden]]", "TODO budget #money"]);
    // a task somewhere under the project, and the project it stands under
    blocks(All(vec![todo(), some(Above, holds("project"))]), &["TODO budget #money"]);
    blocks(some(Children, some(Children, holds("twelve"))), &["project [[Garden]]"]);
    // of the page of a block can be asked in it, too; the page is no parent, and what stands before the first bullet is none
    blocks(some(Parent, named("Notes")), &["TODO budget #money", "cost:: 120", "cost:: twelve", "plain"]);
    blocks(
        All(vec![named("Notes"), not(some(Parent, not(holds("no such"))))]),
        &["kind:: list", "project [[Garden]]", "DONE lone"],
    );
}

#[test]
fn what_a_block_links_to() {
    let links = |what| some(Around::PagesItLinksTo, what);
    blocks(links(named("Garden")), &["see [[Shed]] and [[Garden]]", "project [[Garden]]", "back to [[Plot]]"]);
    blocks(links(Is(Fact::IsDay(day(11), Day::MAX))), &["on [[Dec 12th, 2026]]"]);
    blocks(
        links(Is(Fact::Tagged(vec!["green".into()]))),
        &["see [[Shed]] and [[Garden]]", "project [[Garden]]", "back to [[Plot]]"],
    );
    blocks(Is(Fact::Tag("money".into())), &["tags:: Money", "TODO budget #money"]);
    blocks(
        Is(Fact::LinksItself("Garden".into())),
        &["see [[Shed]] and [[Garden]]", "project [[Garden]]", "back to [[Plot]]"],
    );
}

#[test]
fn from_page_to_page() {
    use Around::{Blocks, LinkedFrom, LinksTo, Within};
    pages(some(Blocks, todo()), &["Notes", "Shed"]);
    pages(some(LinksTo, named("Garden")), &["Notes", "Tools"]);
    // the name of a property leads to a page, too
    pages(some(LinkedFrom, named("Garden")), &["green", "place", "rating", "Shed"]);
    // nothing links to them
    let orphans = All(vec![
        not(some(LinkedFrom, Is(Fact::Name(Compared::Like("%".into()))))),
        not(Is(Fact::IsDay(Day::MIN, Day::MAX))),
    ]);
    pages(orphans, &["Notes", "Shed/Tools/Saw"]);
    let within = |steps, way| some(Within(steps, way), named("plot"));
    pages(within(0, Way::Both), &["Garden"]);
    pages(within(1, Way::Out), &["Garden", "green", "place", "rating", "Shed"]);
    pages(within(2, Way::Out), &["Garden", "green", "place", "rating", "Shed", "Tools"]);
    pages(within(1, Way::In), &["Garden", "Notes", "Tools"]);
    pages(within(2, Way::In), &["Garden", "Notes", "Shed", "Tools"]);
    // each path in one direction: not from the garden to the shed and back to another that links there
    pages(within(1, Way::Both), &["Garden", "green", "Notes", "place", "rating", "Shed", "Tools"]);
}

#[test]
fn comparisons() {
    use Compared::{AtLeast, AtMost, Less, Like, More};
    let says = |name: &str, what| Is(Fact::Says(name.into(), what));
    let number = Worth::Number;
    blocks(says("cost", More(number(5.0))), &["cost:: 120"]);
    blocks(says("cost", AtLeast(number(5.0))), &["cost:: 120", "DONE lone"]);
    blocks(says("cost", Compared::Is("5".into())), &["DONE lone"]);
    blocks(says("cost", Like("TW%ve".into())), &["cost:: twelve"]);
    blocks(says("cost", Like("w%".into())), &[]);
    // it has none, or one of another kind
    blocks(
        All(vec![Is(Fact::Has("cost".into())), not(says("cost", More(number(5.0))))]),
        &["cost:: twelve", "DONE lone"],
    );
    blocks(says("cost", More(Worth::Text("t".into()))), &["cost:: twelve"]);
    blocks(says("due", AtMost(Worth::Day(day(11)))), &["due:: 2026-12-11 14:30"]);
    blocks(says("due", Less(Worth::Day(day(11)))), &[]);
    pages(Is(Fact::PageSays("rating".into(), AtLeast(number(3.0)))), &["Garden"]);
    pages(Is(Fact::Name(Like("shed/%".into()))), &["Shed/Tools/Saw"]);
    pages(Is(Fact::Name(Less(Worth::Text("h".into())))), &["cost", "due", "Garden", "green"]);
    pages(Is(Fact::Under("shed".into())), &["Shed/Tools/Saw"]);
    pages(Is(Fact::NameAbove(Compared::Is("shed".into()))), &[]);
    pages(Is(Fact::NameAbove(Compared::Is("shed/tools".into()))), &["Shed/Tools/Saw"]);
    blocks(Is(Fact::Text(Like("%GARDEN]]".into()))), &["see [[Shed]] and [[Garden]]", "project [[Garden]]"]);
    blocks(Is(Fact::Dated(DateKind::Deadline, Day::MIN, Day::MAX)), &[]);
}

#[test]
fn the_values_of_a_property() {
    let value = |what| Is(Fact::Value(what));
    let of = |what| some(Around::Values("when".into()), what);
    let late = || value(Compared::More(Worth::Day(day(10))));
    let saw = ["on [[Dec 12th, 2026]]"];
    blocks(of(late()), &saw);
    // every one, and none
    blocks(All(vec![Is(Fact::Has("when".into())), not(of(not(late())))]), &[]);
    blocks(of(All(vec![late(), value(Compared::Less(Worth::Day(day(24))))])), &[]);
    blocks(of(value(Compared::Is("2026-12-24".into()))), &saw);
    let of_page = |what| some(Around::ValuesOfPage("tags".into()), value(Compared::Is(what)));
    pages(of_page("Place".into()), &["Garden"]);
    blocks(All(vec![Any(vec![of_page("green".into())]), holds("see")]), &["see [[Shed]] and [[Garden]]"]);
}
