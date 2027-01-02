//! Which properties are used, and with what (chapter 05).
use crate::small::Small;
use facts::{Found, Lists, Question};

const FILES: &[(&str, &str)] = &[
    (
        "pages/Garden.md",
        "tags:: plot, green\n\n- beds\n  status:: open\n  id:: 65f0c0de-0000-4000-8000-00000000000e\n- x\n  collapsed:: true",
    ),
    (
        "pages/Shed.md",
        "- a\n  status:: Open\n  with:: [[Ada]], [[Bo]] and #kin\n- b\n  Status:: open\n  due-date:: soon, or later",
    ),
    ("pages/Org.org", "* c\n:PROPERTIES:\n:status: done\n:END:"),
    ("pages/Code.md", "- ```\n  nothing:: here\n  ```\n- and `no:: such`"),
];

fn said(graph: &Small, lists: &mut Lists, question: Question) -> Vec<String> {
    let Found::Used(used) = graph.ask(lists, &question).rows else { panic!("another kind of answer") };
    used.into_iter().map(|u| format!("{} {}", u.words, u.blocks)).collect()
}
fn names(typed: &str) -> Question {
    Question::Properties { typed: typed.into() }
}
fn values(of: &str, typed: &str) -> Question {
    Question::Values { of: of.into(), typed: typed.into() }
}

#[test]
fn names_and_single_values() {
    let (graph, lists) = (Small::of(FILES), &mut Lists::default());
    assert_eq!(said(&graph, lists, names("")), ["status 4", "due-date 1", "tags 1", "with 1"]);
    assert_eq!(said(&graph, lists, names("dat")), ["due-date 1"]);
    assert_eq!(said(&graph, lists, values("status", "")), ["open 3", "done 1"]);
    assert_eq!(said(&graph, lists, values("STATUS", "do")), ["done 1"]);
    assert_eq!(said(&graph, lists, values("with", "")), ["#kin 1", "[[Ada]] 1", "[[Bo]] 1"]);
    assert_eq!(said(&graph, lists, values("tags", "")), ["green 1", "plot 1"]);
    assert_eq!(said(&graph, lists, values("due date", "")), ["soon, or later 1"]);
    assert_eq!(said(&graph, lists, values("id", "")), [""; 0]);
}

#[test]
fn they_follow_the_pages() {
    let (mut graph, lists) = (Small::of(FILES), &mut Lists::default());
    said(&graph, lists, names(""));
    graph.write("pages/Shed.md", "- a\n  status:: open");
    graph.write("pages/New.md", "- a\n  mood:: good");
    let org = graph.page("pages/Org.org").unwrap().id;
    graph.remove(org);
    let now = said(&graph, lists, names(""));
    assert_eq!(now, ["status 2", "mood 1", "tags 1"]);
    assert_eq!(now, said(&graph, &mut Lists::default(), names("")));
    assert_eq!(said(&graph, lists, values("status", "")), ["open 2"]);
}
