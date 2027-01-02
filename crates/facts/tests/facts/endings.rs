//! How little of a nested name tells it from all others (chapter 04, "Following links").
use crate::small::Small;
use facts::{Found, Lists, Question};
use page::Settings;

fn endings<const N: usize>(graph: &Small, names: [&str; N]) -> Vec<String> {
    let question = Question::Endings { names: names.map(str::to_owned).to_vec() };
    let Found::Endings(endings) = graph.ask(&mut Lists::default(), &question).rows else {
        panic!("these are no endings")
    };
    endings
}

#[test]
fn as_much_of_the_end_as_it_takes() {
    let graph = Small::of(&[
        ("pages/Work___Plans___Spring.md", "- x"),
        ("pages/Work___Plans___Autumn.md", "- x"),
        ("pages/Home___Plans___Autumn.md", "- x"),
        ("pages/Budget.md", "- to [[Old/Work/Plans/Autumn]] and [[Garden/Notes]]"),
        ("pages/Work___Budget.md", "- x"),
        ("pages/Shed___Notes___Tools.md", "- x"),
    ]);
    let is = |name, end: &str| assert_eq!(endings(&graph, [name]), [end], "{name}");
    is("Work/Plans/Spring", "Spring");
    is("work/plans/SPRING", "SPRING"); // as it is written
    is("Home/Plans/Autumn", "Home/Plans/Autumn");
    is("Work/Plans/Autumn", "Work/Plans/Autumn"); // the only linked one ends so too
    is("Old/Work/Plans/Autumn", "Old/Work/Plans/Autumn");
    is("Work/Budget", "Work/Budget"); // a page is called Budget
    is("Garden/Notes", "Garden/Notes"); // Shed/Notes is a page, as one lives under it
    is("Budget", "Budget");
    is("New/Thing", "Thing"); // nobody has heard of it yet
    assert_eq!(endings(&graph, ["Work/Plans/Spring", "Budget", "Shed/Notes/Tools"]), ["Spring", "Budget", "Tools"]);
}

#[test]
fn two_names_of_one_page_need_not_be_told_apart() {
    let graph = Small::of(&[
        ("pages/Work___Plans.md", "alias:: Plans, Old/Plans\n\n- x"),
        ("pages/Work___Tea.md", "- x"),
        ("pages/Green.md", "alias:: Tea\n\n- x"),
    ]);
    assert_eq!(endings(&graph, ["Work/Plans", "Old/Plans", "Work/Tea"]), ["Plans", "Plans", "Work/Tea"]);
}

#[test]
fn what_is_one_name_and_what_reads_like_a_day() {
    let graph = Small::of(&[("pages/Log___2026-12-10.md", "- x")]);
    let whole = ["https://example.org/a/b", "./a/b", "Notes on [[Ada/Lovelace]]", "Work/", "Log/2026-12-10"];
    assert_eq!(endings(&graph, whole), whole);
    assert_eq!(endings(&graph, ["Work/On [[Ada/Lovelace]]", "a// b"]), ["On [[Ada/Lovelace]]", "b"]);
    let slashes = Small::with(Settings { day_title: "yyyy/MM/dd".into(), ..Settings::default() }, &[]);
    assert_eq!(endings(&slashes, ["2026/12/10"]), ["2026/12/10"], "a day is whole");
}

#[test]
fn a_new_page_makes_an_ending_longer_and_goes_again() {
    let mut graph = Small::of(&[("pages/Work___Plans.md", "- x")]);
    let question = Question::Endings { names: vec!["Work/Plans".into()] };
    let mut lists = Lists::default();
    let mut ask = |graph: &Small| graph.ask(&mut lists, &question).rows;
    assert_eq!(ask(&graph), Found::Endings(vec!["Plans".into()]));
    graph.write("pages/Home___Plans.md", "- x");
    assert_eq!(ask(&graph), Found::Endings(vec!["Work/Plans".into()]));
    graph.remove(graph.page("pages/Home___Plans.md").unwrap().id);
    assert_eq!(ask(&graph), Found::Endings(vec!["Plans".into()]));
}
