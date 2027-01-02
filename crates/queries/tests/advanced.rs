//! Logseq's advanced queries (chapter 08): text in, the form of a query out. What the form finds is tried in `facts`.
use conformance::abilities::Subject;
use page::{DateKind, Day, Language, Moment, Priority, Settings, State};
use queries::Compared::{AtLeast, AtMost, Is as Same, Less, Like, More};
use queries::Condition::{All, Any, Is, Not, Some as One};
use queries::Fact::{
    Dated, Has, Holds, IsDay, IsTag, Links, LinksItself, Name, NameAbove, PageHas, PageSays, Priority as Prio, Says,
    State as Task, Tagged, Text, Under, Value,
};
use queries::{Around, Asked, Condition, Key, NotRun, Query, WhyNotRun, Worth};
use std::time::{Duration, Instant};

fn day(year: u16, month: u8, day: u8) -> Day {
    Day::new(year, month, day).unwrap()
}
fn dec(n: u8) -> Day {
    day(2026, 12, n)
}

fn read_here(text: &str, here: Option<&str>) -> Result<Query, NotRun> {
    let now = Moment { day: dec(10), hour: 9, minute: 30, second: 12 };
    Query::read(text, Language::Logseq, &Default::default(), None, Asked { now, here, settings: &Settings::default() })
}
fn read(text: &str) -> Result<Query, NotRun> {
    read_here(text, None)
}
fn blocks(clauses: &str) -> String {
    format!("[:find (pull ?b [*]) :where {clauses}]")
}
fn of(clauses: &str) -> Query {
    let text = blocks(clauses);
    read(&text).unwrap_or_else(|why| panic!("{text}: {why:?}"))
}
/// The same condition with what is in `All` and `Any` in one order.
fn sorted(condition: Condition) -> Condition {
    let each = |these: Vec<Condition>| {
        let mut these: Vec<Condition> = these.into_iter().map(sorted).collect();
        these.sort_by_key(|c| format!("{c:?}"));
        these
    };
    match condition {
        All(these) => All(each(these)),
        Any(these) => Any(each(these)),
        Not(this) => Not(Box::new(sorted(*this))),
        One(around, this) => One(around, Box::new(sorted(*this))),
        is => is,
    }
}
fn all(these: Vec<Condition>) -> Condition {
    sorted(All(these))
}
fn any(these: Vec<Condition>) -> Condition {
    sorted(Any(these))
}
/// What is asked of blocks.
fn what(clauses: &str) -> Condition {
    let query = of(clauses);
    assert!(query.of_blocks, "{clauses}");
    sorted(query.what.unwrap())
}
/// What is asked of pages.
fn pages(clauses: &str) -> Condition {
    let query = of(clauses);
    assert!(!query.of_blocks, "{clauses}");
    sorted(query.what.unwrap())
}
fn one(clauses: &str, fact: queries::Fact) {
    assert_eq!(what(clauses), Is(fact), "{clauses}");
}
fn not(c: Condition) -> Condition {
    Not(Box::new(c))
}
fn some(around: Around, c: Condition) -> Condition {
    One(around, Box::new(c))
}
fn refs(c: Condition) -> Condition {
    some(Around::PagesItLinksTo, c)
}
fn all_states_but(state: State) -> Vec<State> {
    use State::*;
    let all = [Todo, Doing, Now, Later, Waiting, Wait, Started, InProgress, Done, Canceled, Cancelled];
    all.into_iter().filter(|s| *s != state).collect()
}
fn dated(kind: DateKind, from: Day, to: Day) -> Condition {
    Is(Dated(kind, from, to))
}
const SCHEDULED: DateKind = DateKind::Scheduled;
const DEADLINE: DateKind = DateKind::Deadline;

#[test]
fn the_block_itself() {
    one(r#"[?b :block/marker "TODO"]"#, Task(vec![State::Todo]));
    one(r#"[?b :block/marker ?m] [(contains? #{"NOW" "DOING"} ?m)]"#, Task(vec![State::Doing, State::Now]));
    one(r#"[?b :block/marker ?m] [(contains? ["DONE"] ?m)]"#, Task(vec![State::Done]));
    one(r#"[?b :block/marker ?m] [(= ?m "DONE")]"#, Task(vec![State::Done]));
    one(r#"[?b :block/marker ?m] [(== "DONE" ?m)]"#, Task(vec![State::Done]));
    one(r#"[?b :block/marker ?m] [(not= ?m "DONE")]"#, Task(all_states_but(State::Done)));
    one(r#"[?b :block/priority "B"]"#, Prio(vec![Priority::B]));
    one(r#"[?b :block/priority ?p] [(< ?p "C")]"#, Prio(vec![Priority::A, Priority::B]));
    one(r#"[?b :block/priority ?p] [(>= "B" ?p)]"#, Prio(vec![Priority::A, Priority::B]));
    one(r#"[?b :page/marker "TODO"]"#, Task(vec![State::Todo]));
    one(r#"[?b :block/content ?c] [(clojure.string/includes? ?c "tea")]"#, Holds("tea".into()));
    one(r#"[?b :block/content ?c] [(= ?c "tea")]"#, Text(Same("tea".into())));
    one(r#"[?b :block/content "tea"]"#, Text(Same("tea".into())));
    assert_eq!(what(r#"[?b :block/content ?c] [(not= ?c "tea")]"#), not(Is(Text(Same("tea".into())))));
    assert_eq!(what("[?b :block/content _]"), all(vec![]));
}

#[test]
fn dates_and_numbers_that_are_no_day() {
    let d = "[?b :block/deadline ?d]";
    let cases = [
        ("[(< ?d 20261210)]", Day::MIN, dec(9)),
        ("[(<= ?d 20261210)]", Day::MIN, dec(10)),
        ("[(> ?d 20261210)]", dec(11), Day::MAX),
        ("[(>= ?d 20261210)]", dec(10), Day::MAX),
        ("[(> 20261210 ?d)]", Day::MIN, dec(9)),
        ("[(= ?d 20261210)]", dec(10), dec(10)),
        // compared as the numbers they are
        ("[(< ?d 20261399)]", Day::MIN, dec(31)),
        ("[(<= ?d 20261399)]", Day::MIN, dec(31)),
        ("[(> ?d 20261399)]", day(2027, 1, 1), Day::MAX),
        ("[(<= ?d 20260231)]", Day::MIN, day(2026, 2, 28)),
        ("[(>= ?d 20260231)]", day(2026, 3, 1), Day::MAX),
        ("[(< ?d 20260300)]", Day::MIN, day(2026, 2, 28)),
        ("[(>= ?d 20260000)]", day(2026, 1, 1), Day::MAX),
        ("[(<= ?d 999999999)]", Day::MIN, Day::MAX),
    ];
    for (test, from, to) in cases {
        assert_eq!(what(&format!("{d} {test}")), dated(DEADLINE, from, to), "{test}");
    }
    let (from, to) = match what(&format!("{d} [(= ?d 20261399)]")) {
        Is(Dated(_, from, to)) => (from, to),
        other => panic!("{other:?}"),
    };
    assert!(from > to);
    assert_eq!(what("[?b :block/scheduled 20261201]"), dated(SCHEDULED, dec(1), dec(1)));
    assert_eq!(
        what("[?b :block/scheduled ?d] [(not= ?d 20261201)]"),
        all(vec![dated(SCHEDULED, Day::MIN, Day::MAX), not(dated(SCHEDULED, dec(1), dec(1)))])
    );
    assert_eq!(
        what("[?b :block/scheduled ?d] [(contains? #{20261201 20261203} ?d)]"),
        any(vec![dated(SCHEDULED, dec(1), dec(1)), dated(SCHEDULED, dec(3), dec(3))])
    );
    assert_eq!(what("[?b :block/scheduled ?d]"), dated(SCHEDULED, Day::MIN, Day::MAX));
    assert_eq!(
        what("[(missing? $ ?b :block/deadline)]  [?b :block/content]"),
        not(dated(DEADLINE, Day::MIN, Day::MAX))
    );
}

#[test]
fn has_a_field() {
    for clause in ["[?b :block/scheduled _]", "[?b :block/scheduled ?unused]", "[?b :block/scheduled]"] {
        assert_eq!(what(clause), dated(SCHEDULED, Day::MIN, Day::MAX), "{clause}");
    }
    assert_eq!(what("[?b :block/refs _]"), refs(all(vec![])));
    assert_eq!(what("[?b :block/refs ?unused]"), refs(all(vec![])));
    assert_eq!(what("[?b :block/page ?p]"), all(vec![]));
    assert_eq!(what("[?b :block/page ?p] [?p :block/tags]"), some(Around::ValuesOfPage("tags".into()), all(vec![])));
    assert_eq!(what("[?b :block/page ?p] [?p :block/namespace ?n]"), Is(NameAbove(Like("%".into()))));
    one("[?b :block/priority ?p]", Prio(vec![Priority::A, Priority::B, Priority::C]));
}

#[test]
fn properties() {
    let p = "[?b :block/properties ?props]";
    one(&format!("{p} [(get ?props :Some_Key) ?v]"), Has("some-key".into()));
    one(&format!("{p} [(get ?props :type)]"), Has("type".into()));
    one(&format!(r#"{p} [(get-in ?props [:type]) ?v] [(= ?v "book")]"#), Says("type".into(), Same("book".into())));
    one(
        &format!(r#"{p} [(get ?props :type) "#)
            .replace("[(get ?props :type) ", r#"[(get ?props :type) ?v] [(contains? ?v "a")]"#),
        Says("type".into(), Same("a".into())),
    );
    one(&format!(r#"{p} [(get ?props :who) ?v] [(= ?v "[[Ada]]")]"#), Says("who".into(), Same("Ada".into())));
    one(&format!("{p} [(get ?props :cost) ?v] [(> ?v 3)]"), Says("cost".into(), More(Worth::Number(3.0))));
    one(&format!("{p} [(get ?props :cost) ?v] [(>= 3 ?v)]"), Says("cost".into(), AtMost(Worth::Number(3.0))));
    one(&format!(r#"{p} [(get ?props :cost) ?v] [(< ?v "m")]"#), Says("cost".into(), Less(Worth::Text("m".into()))));
    assert_eq!(
        what(&format!("{p} [(get ?props :cost) ?v] [(>= ?v 3)] [(< ?v 9)]")),
        all(vec![
            Is(Says("cost".into(), Less(Worth::Number(9.0)))),
            Is(Says("cost".into(), AtLeast(Worth::Number(3.0))))
        ])
    );
    assert_eq!(
        what(&format!(r#"{p} [(get ?props :k) ?v] [(not= ?v "a")]"#)),
        some(Around::Values("k".into()), not(Is(Value(Same("a".into())))))
    );
    assert_eq!(
        what(&format!(r#"{p} [(get ?props :k) ?v] [(contains? #{{"a" "b"}} ?v)]"#)),
        any(vec![Is(Says("k".into(), Same("a".into()))), Is(Says("k".into(), Same("b".into())))])
    );
    assert_eq!(
        what(&format!(r#"{p} [(get ?props :k) ?v] (not [(contains? ?v "a")])"#)),
        all(vec![Is(Has("k".into())), not(Is(Says("k".into(), Same("a".into()))))])
    );
}

#[test]
fn links() {
    one(r#"[?b :block/refs ?r] [?r :block/name "garden"]"#, LinksItself("garden".into()));
    one(r#"[?r :block/original-name "Garden"] [?b :block/refs ?r]"#, LinksItself("Garden".into()));
    one(r#"[?b :block/ref-pages ?r] [?r :block/name "garden"]"#, LinksItself("garden".into()));
    one(r#"[?b :block/path-refs ?r] [?r :block/name "garden"]"#, Links("garden".into()));
    assert_eq!(
        what(r#"[?b :block/path-refs ?r] [?r :block/name ?n] [(contains? #{"a" "b"} ?n)]"#),
        any(vec![Is(Links("a".into())), Is(Links("b".into()))])
    );
    assert_eq!(what("[?b :block/refs ?r] [?r :block/journal? true]"), refs(Is(IsDay(Day::MIN, Day::MAX))));
    assert_eq!(what("[?b :block/refs ?r] [?r :block/journal? false]"), refs(not(Is(IsDay(Day::MIN, Day::MAX)))));
    // of one page both
    assert_eq!(
        what(r#"[?b :block/refs ?r] [?r :block/name "a"] [?r :block/journal? true]"#),
        refs(all(vec![Is(Name(Same("a".into()))), Is(IsDay(Day::MIN, Day::MAX))]))
    );
    // two pages of their own
    assert_eq!(
        what(r#"[?b :block/refs ?r] [?r :block/name "a"] [?b :block/refs ?s] [?s :block/name "c"]"#),
        all(vec![Is(LinksItself("a".into())), Is(LinksItself("c".into()))])
    );
    assert_eq!(what("[?b :block/refs ?r] [?r :block/properties ?q] [(get ?q :k) ?v]"), refs(Is(PageHas("k".into()))));
    assert_eq!(
        what(r#"[?b :block/refs ?r] [?r :block/tags ?t] [?t :block/name "x"]"#),
        refs(Is(Tagged(vec!["x".into()])))
    );
    assert_eq!(what(r#"[?b :block/refs ?r] (not [?r :block/name "x"])"#), refs(not(Is(Name(Same("x".into()))))));
    assert_eq!(
        what(r#"[?b :block/content] (not [?b :block/refs ?r] [?r :block/name "x"])"#),
        not(Is(LinksItself("x".into())))
    );
}

#[test]
fn the_page_of_a_block() {
    let p = "[?b :block/page ?p]";
    one(&format!(r#"{p} [?p :block/name "a"]"#), Name(Same("a".into())));
    one(&format!(r#"{p} [?p :block/original-name ?n] [(= ?n "[[A]]")]"#), Name(Same("A".into())));
    one(&format!(r#"{p} [?p :block/name ?n] [(clojure.string/starts-with? ?n "shed/")]"#), Name(Like("shed/%".into())));
    one(&format!("{p} [?p :block/journal? true]"), IsDay(Day::MIN, Day::MAX));
    one(&format!("{p} [?p :block/journal-day ?d] [(> ?d 20261201)]"), IsDay(dec(2), Day::MAX));
    one(&format!(r#"{p} [?p :block/tags ?t] [?t :block/name "x"]"#), Tagged(vec!["x".into()]));
    assert_eq!(
        what(&format!(r#"{p} [?p :block/tags ?t] (not [?t :block/name "x"])"#)),
        some(Around::ValuesOfPage("tags".into()), not(Is(Value(Same("x".into())))))
    );
    assert_eq!(
        what(&format!(r#"{p} [?p :block/namespace ?n] [?n :block/name "shed"]"#)),
        Is(NameAbove(Same("shed".into())))
    );
    assert_eq!(
        what(&format!(r#"{p} [?p :block/properties ?q] [(get ?q :status) ?s] [(= ?s "active")]"#)),
        Is(PageSays("status".into(), Same("active".into())))
    );
    assert_eq!(what(&format!(r#"{p} (not [?p :block/name "a"])"#)), not(Is(Name(Same("a".into())))));
}

#[test]
fn pages_that_are_sought() {
    assert_eq!(pages(r#"[?b :block/name "a"]"#), Is(Name(Same("a".into()))));
    assert_eq!(pages(r#"[?t :block/name "x"] [?b :block/tags ?t]"#), Is(Tagged(vec!["x".into()])));
    assert_eq!(
        pages(r#"[?b :block/name ?n] [?b :block/properties ?q] [(get ?q :k) ?v]"#),
        all(vec![Is(PageHas("k".into())), all(vec![])].into_iter().filter(|c| *c != all(vec![])).collect()).into_one()
    );
    assert_eq!(pages("[?b :block/journal? true]"), Is(IsDay(Day::MIN, Day::MAX)));
    assert_eq!(pages(r#"(page-property ?b :k "v")"#), Is(PageSays("k".into(), Same("v".into()))));
    assert_eq!(pages("(has-page-property ?b :k_l)"), Is(PageHas("k-l".into())));
    assert_eq!(pages("(all-page-tags ?b)"), Is(IsTag));
    assert_eq!(pages(r#"(namespace ?b "Shed")"#), Is(Under("Shed".into())));
    assert_eq!(pages(r##"(page-tags ?b #{"a" "b"})"##), Is(Tagged(vec!["a".into(), "b".into()])));
    assert_eq!(pages(r#"(page-tags ?b "a")"#), Is(Tagged(vec!["a".into()])));
}

/// `All` of one, as the form has it.
trait IntoOne {
    fn into_one(self) -> Condition;
}
impl IntoOne for Condition {
    fn into_one(self) -> Condition {
        match self {
            All(mut these) if these.len() == 1 => these.remove(0),
            other => other,
        }
    }
}

#[test]
fn rules() {
    one(r#"(task ?b #{"DONE"})"#, Task(vec![State::Done]));
    one(r#"(task ?b "TODO")"#, Task(vec![State::Todo]));
    one(r#"(priority ?b #{"A"})"#, Prio(vec![Priority::A]));
    one(r#"(property ?b :A_b "v")"#, Says("a-b".into(), Same("v".into())));
    one(r#"(property ?b :n 5)"#, Says("n".into(), Same("5".into())));
    one("(has-property ?b :k)", Has("k".into()));
    one(r#"(page-ref ?b "garden")"#, Links("garden".into()));
    one(r#"(page-ref ?b "[[Garden]]")"#, Links("Garden".into()));
    one("(between ?b 20261201 20261205)", IsDay(dec(1), dec(5)));
    one(r#"(page ?b "a")"#, Name(Same("a".into())));
    one(r#"(block-content ?b "Tea")"#, Holds("Tea".into()));
    let of_page = r#"[?b :block/page ?p] (page-property ?p :k "v")"#;
    one(of_page, PageSays("k".into(), Same("v".into())));
}

#[test]
fn not_or_and() {
    let todo = || Is(Task(vec![State::Todo]));
    let a = || Is(Prio(vec![Priority::A]));
    let link = || Is(Links("x".into()));
    assert_eq!(what(r#"(task ?b "TODO") (not (priority ?b "A"))"#), all(vec![not(a()), todo()]));
    assert_eq!(what(r#"(or (task ?b "TODO") (priority ?b "A"))"#), any(vec![a(), todo()]));
    assert_eq!(
        what(r#"(or (and (task ?b "TODO") (priority ?b "A")) (page-ref ?b "x"))"#),
        any(vec![all(vec![a(), todo()]), link()])
    );
    assert_eq!(
        what(r#"(task ?b "TODO") (not-join [?b] [?b :block/page ?p] [?p :block/name "a"])"#),
        all(vec![not(Is(Name(Same("a".into())))), todo()])
    );
    assert_eq!(
        what(r#"(task ?b "TODO") (or-join [?b] [?b :block/scheduled ?d] (priority ?b "A"))"#),
        all(vec![any(vec![dated(SCHEDULED, Day::MIN, Day::MAX), a()]), todo()])
    );
    assert_eq!(
        what(r#"(task ?b "TODO") (not (not (or (priority ?b "A") (and (page-ref ?b "x")))))"#),
        all(vec![not(not(any(vec![a(), link()]))), todo()])
    );
    assert_eq!(what(r#"(and (task ?b "TODO") (and (priority ?b "A")))"#), all(vec![a(), todo()]));
    // a field that only stands within `not` counts only there
    assert_eq!(
        what(r#"(task ?b "TODO") (not [?b :block/deadline ?d] [(< ?d 20261210)])"#),
        all(vec![not(dated(DEADLINE, Day::MIN, dec(9))), todo()])
    );
    assert_eq!(
        what(r#"[?b :block/deadline ?d] (not [(< ?d 20261210)])"#),
        all(vec![not(dated(DEADLINE, Day::MIN, dec(9))), dated(DEADLINE, Day::MIN, Day::MAX)])
    );
}

const DATES: &str = "(or [?b :block/scheduled ?d] [?b :block/deadline ?d]
    (and [?b :block/page ?p] [?p :block/journal-day ?d])
    (and [?b :block/refs ?r] [?r :block/journal-day ?d]))";

/// Each branch of the `or` over dates, whatever their order.
fn branches(clauses: &str) -> Vec<String> {
    let Any(these) = what(clauses) else { panic!("{:?}", what(clauses)) };
    let mut these: Vec<String> = these.iter().map(|c| format!("{c:?}")).collect();
    these.sort();
    these
}

#[test]
fn an_or_over_dates() {
    let said = |all: Vec<Condition>| {
        let mut all: Vec<String> = all.iter().map(|c| format!("{c:?}")).collect();
        all.sort();
        all
    };
    let day_of = |from, to| Is(IsDay(from, to));
    let one = |from: Day, to: Day| {
        said(vec![dated(SCHEDULED, from, to), dated(DEADLINE, from, to), day_of(from, to), refs(day_of(from, to))])
    };
    assert_eq!(branches(&format!("{DATES} [(> ?d 20261210)]")), one(dec(11), Day::MAX));
    assert_eq!(branches(&format!("[(> ?d 20261210)] {DATES}")), one(dec(11), Day::MAX));
    let both = |a: Condition, b: Condition| all(vec![a, b]);
    let (low, high) = ((dec(2), Day::MAX), (Day::MIN, dec(8)));
    let two = said(vec![
        both(dated(SCHEDULED, high.0, high.1), dated(SCHEDULED, low.0, low.1)),
        both(dated(DEADLINE, high.0, high.1), dated(DEADLINE, low.0, low.1)),
        both(day_of(high.0, high.1), day_of(low.0, low.1)),
        // one page is both
        refs(both(day_of(high.0, high.1), day_of(low.0, low.1))),
    ]);
    assert_eq!(branches(&format!("{DATES} [(> ?d 20261201)] [(< ?d 20261209)]")), two);
    // with an `or-join`, and said by a `not`
    let join = DATES.replacen("(or ", "(or-join [?b ?d] ", 1);
    assert_eq!(branches(&format!("{join} [(> ?d 20261210)]")), one(dec(11), Day::MAX));
    assert!(read(&blocks(&format!("{DATES} (not [(< ?d 20261210)])"))).is_ok());
    // without a comparison it is that one of them is there
    assert_eq!(branches(DATES).len(), 4);
}

#[test]
fn the_options() {
    let map = |options: &str| read(&format!("{{:query {} {options}}}", blocks(r#"(task ?b "TODO")"#))).unwrap();
    assert!(!map("").each_alone);
    assert!(map(":remove-block-children? false").each_alone);
    assert!(!map(":remove-block-children? true").each_alone);
    assert!(read("{:query (task TODO) :remove-block-children? false}").unwrap().each_alone);
    let view = map(":view (fn [r] r) :title \"x\"");
    assert_eq!(view.left_out.len(), 1);

    let order = |program: &str| -> Result<Vec<(Key, bool)>, NotRun> {
        let text = format!("{{:query (task TODO) :result-transform {program}}}");
        Ok(read(&text)?.order.into_iter().map(|by| (by.what, by.ascending)).collect())
    };
    let sort = |body: &str| order(&format!("(fn [r] {body})"));
    let get = |what: &str| format!("(fn [h] (get h :block/{what}))");
    let stock = r#"(sort-by (fn [h] (get h :block/priority "Z")) r)"#;
    let date = |kind| Key::Date(kind);
    assert_eq!(sort(stock).unwrap(), [(Key::Priority, false)]);
    assert_eq!(sort(r#"(reverse (sort-by (fn [h] (get h :block/priority "")) r))"#).unwrap(), [(Key::Priority, true)]);
    assert_eq!(sort(r#"(sort-by (fn [h] (get h :block/priority "0")) > r)"#).unwrap(), [(Key::Priority, true)]);
    assert_eq!(sort(&format!("(sort-by {} > r)", get("scheduled"))).unwrap(), [(date(SCHEDULED), false)]);
    assert_eq!(sort(&format!("(sort-by {} < r)", get("deadline"))).unwrap(), [(date(DEADLINE), true)]);
    assert_eq!(sort(&format!("(reverse (sort-by {} r))", get("content"))).unwrap(), [(Key::Text, false)]);
    assert_eq!(sort(&format!("(reverse (sort-by {} > r))", get("content"))).unwrap(), [(Key::Text, true)]);
    let juxt = format!(r#"(sort-by (juxt (fn [h] (get h :block/priority "Z")) {}) r)"#, get("deadline"));
    assert_eq!(sort(&juxt).unwrap(), [(Key::Priority, false), (date(DEADLINE), true)]);
    assert_eq!(sort("(sort-by (fn [x] (get x :block/deadline 99999999)) r)").unwrap(), [(date(DEADLINE), true)]);
    // the transform decides before `sort-by`
    let both = read(
        "{:query (and (task TODO) (sort-by page)) :result-transform (fn [r] (sort-by (fn [h] (get h :block/content)) r))}",
    );
    assert_eq!(both.unwrap().order.iter().map(|by| by.what.clone()).collect::<Vec<_>>(), [Key::Text, Key::Page]);
    // and with a datalog query
    let datalog = map(&format!(":result-transform (fn [r] {stock})"));
    assert_eq!(datalog.order.len(), 1);

    for body in [
        r#"(sort-by (fn [h] (get h :block/priority "A")) r)"#,
        r#"(sort-by (fn [h] (get h :block/priority "Z")) > r)"#,
        r#"(reverse (sort-by (fn [h] (get h :block/priority "Z")) r))"#,
        "(sort-by (fn [h] (get h :block/deadline 0)) r)",
        "(sort-by (fn [h] (get h :block/deadline 99999999)) > r)",
    ] {
        assert!(sort(body).is_ok(), "{body}");
    }
    for body in [
        "(sort-by (fn [h] (get h :block/created-at)) r)",
        "(sort-by (fn [h] (get x :block/content)) r)",
        "(sort-by (fn [h] (get h :block/content)) x)",
        "(sort-by :block/content r)",
        "(sort-by (juxt) r)",
        "(take 5 r)",
        "r",
    ] {
        assert_eq!(sort(body).unwrap_err().why, WhyNotRun::NotBuilt, "{body}");
    }
    let refused = order(":sort-by-priority").unwrap_err();
    assert_eq!((refused.why, refused.part.as_str()), (WhyNotRun::NotBuilt, ":sort-by-priority"));
}

pub(crate) struct Mine;
impl Subject for Mine {
    fn relative_day(&mut self, today: &str, text: &str, input: bool) -> Option<String> {
        assert_eq!(today, "2026-12-10");
        let query = read(&format!(
            "{{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/deadline ?d] [(= ?d ?x)]] :inputs [{text}]}}"
        ));
        let Some(Is(Dated(_, day, _))) = query.ok().filter(|_| input)?.what else { return None };
        Some(day.as_said("yyyy-MM-dd"))
    }
}

#[test]
fn inputs() {
    let data = conformance::fixtures::json("dates/relative-days.json");
    for (text, wanted) in data["in_inputs"].as_object().unwrap() {
        assert_eq!(Mine.relative_day("2026-12-10", text, true).as_deref(), wanted.as_str(), "{text}");
    }
    let with = |input: &str, test: &str, here| {
        let text = format!(
            "{{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/page ?p] [?p :block/name ?n] {test}] :inputs [{input}]}}"
        );
        read_here(&text, here).map(|q| q.what.unwrap())
    };
    let named = |name: &str| Is(Name(Same(name.into())));
    for input in [":current-page", ":query-page"] {
        assert_eq!(with(input, "[(= ?n ?x)]", Some("Here")).unwrap(), named("Here"));
        assert_eq!(with(input, "[(= ?n ?x)]", None).unwrap(), named("Dec 10th, 2026"));
    }
    assert_eq!(with(r#""[[a \"b\"]]""#, "[(= ?n ?x)]", None).unwrap(), named("a \"b\""));
    assert_eq!(with(r#"#{"a" "b"}"#, "[(contains? ?x ?n)]", None).unwrap(), any(vec![named("a"), named("b")]));
    assert_eq!(with(r#"["a"]"#, "[(contains? ?x ?n)]", None).unwrap(), named("a"));
    // an input stands for the value in a pattern, too
    let text = r#"{:query [:find (pull ?b [*]) :in $ ?s :where [?b :block/marker ?s]] :inputs ["NOW"]}"#;
    assert_eq!(read(text).unwrap().what, Some(Is(Task(vec![State::Now]))));
    let text = r#"{:query [:find (pull ?b [*]) :in $ ?m :where (task ?b ?m)] :inputs [#{"NOW"}]}"#;
    assert_eq!(read(text).unwrap().what, Some(Is(Task(vec![State::Now]))));
}

fn refused(text: &str, why: WhyNotRun, part: &str) {
    match read(text) {
        Err(found) => assert_eq!((found.why, found.part.as_str()), (why, part), "{text}"),
        Ok(query) => panic!("{text}: {query:?}"),
    }
}

#[test]
fn reasons_name_the_smallest_part() {
    use WhyNotRun::{DoesNotFit as Unfit, NotBuilt, NotKnown, NotWhole};
    let find = |find: &str, why, part| refused(&format!("[:find {find} :where [?b :block/marker _]]"), why, part);
    find("(count ?b)", NotKnown, "count");
    find("(sum ?b)", NotKnown, "sum");
    find("(pull ?b [:block/unknown])", Unfit, "(pull ?b [:block/unknown])");
    assert!(read("[:find (pull ?b [:block/content]) :keys item :where [?b :block/marker _]]").is_ok());
    find("(pull ?b [*]) (pull ?c [*])", Unfit, "(pull ?c [*])");
    find("(pull ?b [*]) .", Unfit, ".");
    find("?b", Unfit, "?b");
    find("[(pull ?b [*]) ...]", Unfit, "[(pull ?b [*]) ...]");
    let marker = "[?b :block/marker _]";
    refused(&format!("[:find (pull ?b [*]) :with ?c :where {marker}]"), Unfit, ":with");
    refused(&format!("[:find (pull ?b [*]) :keys a b :where {marker}]"), Unfit, ":keys");
    refused(&format!("[:find (pull ?b [*]) :in $ % :where {marker}]"), Unfit, "%");
    refused(&format!("{{:query [:find (pull ?b [*]) :where {marker}] :rules [[(a ?b)]]}}"), Unfit, ":rules");
    assert!(read(&blocks("[?b :block/parent ?x]")).is_ok());
    refused(&blocks(r#"[?b :block/left ?x]"#), NotKnown, ":block/left");
    refused(&blocks(r#"(mine ?b)"#), NotKnown, "mine");
    refused(&blocks(r#"(task ?b "TODO") [(re-find ?p ?b)]"#), NotKnown, "re-find");
    refused(&blocks(r#"(task ?b "TOOD")"#), NotKnown, "TOOD");
    refused(&blocks(r#"[?b :block/marker ?m] [(contains? #{"NOW" "DOIGN"} ?m)]"#), NotKnown, "DOIGN");
    refused(&blocks(r#"[?b :block/priority "D"]"#), NotKnown, "D");
    let journal = r#"[?b :block/journal? "true"]"#;
    refused(&blocks(journal), Unfit, journal);
    let wrong = |clause: &str, why| refused(&blocks(&format!("(task ?b \"TODO\") {clause}")), why, clause);
    // another block, which nothing ties to the sought one, or which shares its page
    wrong(r#"[?c :block/marker "DONE"]"#, Unfit);
    wrong("(task ?c \"DONE\")", Unfit);
    wrong("[?b :block/name \"x\"]", Unfit);
    refused(&blocks("[?b :block/page ?p] [?b :block/refs ?p]"), Unfit, "[?b :block/refs ?p]");
    refused(&blocks("[?b :block/scheduled ?d] [?b :block/deadline ?d]"), Unfit, "[?b :block/scheduled ?d]");
    let two = "[(< ?d ?e)]";
    refused(&blocks(&format!("[?b :block/scheduled ?d] [?b :block/deadline ?e] {two}")), Unfit, two);
    wrong("[(= 1 1)]", Unfit);
    refused(&blocks("[?b :block/marker] [(< ?x 1)]"), NotWhole, "?x");
    refused(&blocks("[?b :block/marker] (not [(< ?x 1)])"), NotWhole, "?x");
    refused(&blocks("[?b :block/marker] (not-join [?z] [?b :block/marker])"), NotWhole, "?z");
    refused(&blocks("[?b :block/marker] [?x :block/marker]"), Unfit, "[?x :block/marker]");
    refused(&blocks("[(missing? $ ?b :block/deadline)]"), NotWhole, "?b");
    refused(&blocks("[?b :block/page ?p] [?p :block/marker ?m]"), Unfit, "[?p :block/marker ?m]");
    refused(&blocks("[?b :block/refs ?r] [?r :block/refs ?s]"), Unfit, "[?r :block/refs ?s]");
    refused(&blocks("[?b :block/properties _]"), NotBuilt, "[?b :block/properties _]");
    refused(&blocks("[?b :block/properties ?q]"), NotBuilt, "[?b :block/properties ?q]");
    refused(&blocks("[?b :block/path-refs ?r]"), NotBuilt, "[?b :block/path-refs ?r]");
    let journal = "[?b :block/path-refs ?r] [?r :block/journal? true]";
    refused(&blocks(journal), NotBuilt, "[?b :block/path-refs ?r]");
    let percent = r#"[(clojure.string/starts-with? ?n "5%")]"#;
    refused(&blocks(&format!("[?b :block/page ?p] [?p :block/name ?n] {percent}")), NotBuilt, percent);
    refused(&blocks(r#"(or [?b :block/marker "TODO"] (mine ?b))"#), NotKnown, "mine");
    let shared = r#"(or [?r :block/name "x"] [?b :block/marker "NOW"])"#;
    refused(&blocks(&format!("[?b :block/refs ?r] {shared}")), Unfit, shared);
    let shared = r#"(not [?r :block/name "x"] [?b :block/marker "NOW"])"#;
    refused(&blocks(&format!("[?b :block/refs ?r] {shared}")), Unfit, shared);
    wrong("(or)", NotWhole);
    wrong("(not)", NotWhole);
    wrong("(and)", NotWhole);
    refused("[:find (pull ?b [*]) :where]", NotWhole, ":where");
    refused("[:find (pull ?b [*])]", NotWhole, ":where");
    refused("[:find :where [?b :block/marker]]", NotWhole, ":find");
    refused("[:find (pull ?b [*]) :where (not [?b :block/marker])]", NotWhole, "?b");
    let unclosed = r#"[:find (pull ?b [*]) :where [?b :block/marker]"#;
    refused(unclosed, NotWhole, unclosed);
    refused(&blocks("(not [?b :block/marker)"), NotWhole, "[?b :block/marker)]");
    // too few inputs, and too many
    for (names, inputs, part) in [("$ ?a ?c", "[1]", "?c"), ("$", "[1]", ":inputs"), ("$ ?a", "[]", "?a")] {
        let text = format!("[:find (pull ?b [*]) :in {names} :where [?b :block/marker]]");
        refused(&format!("{{:query {text} :inputs {inputs}}}"), NotWhole, part);
    }
    let input = |input: &str, why| {
        let text = format!("{{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/marker ?x]] :inputs [{input}]}}");
        refused(&text, why, input);
    };
    refused(
        "{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/marker ?x]] :inputs [:current-block]}",
        Unfit,
        "[?b :block/marker ?x]",
    );
    input(":right-now-ms", NotKnown);
    input(":+7", NotKnown);
    input("foo", Unfit);
    let nested = "{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/marker ?x]] :inputs [[[1]]]}";
    refused(nested, Unfit, "[1]");
    // a map of its own inside
    refused("{:query {:find [?b]}}", Unfit, "{:find [?b]}");
    refused("[ :find (count ?b) :where [?b :block/marker]]", NotKnown, "count");
    refused(
        "{:query [:find (pull ?b [*]) :where [?b :block/marker]] extra}",
        NotWhole,
        "{:query [:find (pull ?b [*]) :where [?b :block/marker]] extra}",
    );
}

#[test]
fn a_clause_too_many_is_never_passed_over() {
    let good = [r#"(task ?b "TODO")"#, "[?b :block/page ?p]", "[?p :block/journal? true]"];
    let bad = [
        "[?b :block/previous ?x]",
        "[?x :block/parent ?b]",
        "[?b :block/left ?x]",
        "(mine ?b)",
        "(mine ?b ?x)",
        r#"[?c :block/marker "TODO"]"#,
        "[?c :block/page ?p]",
        "(task ?c \"TODO\")",
        "[?b :block/uuid ?u]",
        "[(< ?zz 1)]",
        "(not [?c :block/page ?p])",
        "(not-join [?p] [?c :block/page ?p])",
        "(or [?c :block/marker] [?b :block/marker])",
    ];
    for extra in bad {
        for at in 0..=good.len() {
            let mut all = good.to_vec();
            all.insert(at, extra);
            let text = blocks(&all.join(" "));
            assert!(read(&text).is_err(), "{text}: {:?}", read(&text));
        }
    }
}

/// The clauses of a `[… :where a b c]`, and what stands before and behind them.
fn clauses_of(query: &str) -> Option<(&str, Vec<&str>, &str)> {
    let begin = query.find(":where")? + ":where".len();
    let (mut depth, mut start, mut quoted, mut found) = (0, None, false, Vec::new());
    for (at, c) in query[begin..].char_indices().map(|(at, c)| (at + begin, c)) {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' | '(' | '{' => {
                start = start.or((depth == 0).then_some(at));
                depth += 1;
            }
            ']' | ')' | '}' if depth == 0 => return Some((&query[..begin], found, &query[at..])),
            ']' | ')' | '}' => {
                depth -= 1;
                if depth == 0 {
                    found.push(&query[start.take()?..=at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Every order of them.
fn orders(n: usize, at: &mut Vec<usize>, each: &mut impl FnMut(&[usize])) {
    if at.len() == n {
        return each(at);
    }
    for i in 0..n {
        if !at.contains(&i) {
            at.push(i);
            orders(n, at, each);
            at.pop();
        }
    }
}

#[test]
fn the_examples_in_every_order() {
    let data = conformance::fixtures::json("queries/advanced.json");
    let mut tried = 0;
    for case in data["cases"].as_array().unwrap() {
        let text = case["query"].as_str().unwrap();
        let text = text.strip_prefix("#+BEGIN_QUERY").unwrap().strip_suffix("#+END_QUERY").unwrap().trim();
        let Some((before, clauses, behind)) = clauses_of(text) else { continue };
        let first = read_here(text, Some("Garden"));
        orders(clauses.len(), &mut Vec::new(), &mut |order| {
            let these: Vec<&str> = order.iter().map(|&i| clauses[i]).collect();
            let again = format!("{before} {} {behind}", these.join("\n"));
            assert_eq!(read_here(&again, Some("Garden")), first, "{again}");
            tried += 1;
        });
    }
    assert!(tried > 10_000, "{tried}");
}

/// Clauses of the language, good and bad.
const POOL: [&str; 36] = [
    "[?b :block/marker ?m]",
    r#"[(contains? #{"NOW" "TODO"} ?m)]"#,
    "[?b :block/priority ?m]",
    "[?b :block/page ?p]",
    "[?p :block/journal? true]",
    "[?p :block/journal-day ?d]",
    "[(>= ?d ?from)]",
    "[(< ?d 20261399)]",
    "[?b :block/scheduled ?d]",
    "[?b :block/refs ?r]",
    r#"[?r :block/name "a"]"#,
    "[?r :block/journal-day ?d]",
    "[?b :block/path-refs ?s]",
    r#"[?s :block/name "c"]"#,
    "[?p :block/tags ?t]",
    r#"[?t :block/name "x"]"#,
    "[?p :block/namespace ?n]",
    r#"[?n :block/name "shed"]"#,
    "[?b :block/properties ?q]",
    "[(get ?q :k) ?v]",
    "[(> ?v 3)]",
    "[(missing? $ ?b :block/deadline)]",
    r#"(not [?r :block/name "x"])"#,
    r#"(task ?b #{"DONE"})"#,
    r#"(page-ref ?b "a")"#,
    r#"(not (priority ?b "A"))"#,
    "(or [?b :block/scheduled ?d] [?b :block/deadline ?d])",
    "(or-join [?b ?d] [?b :block/deadline ?d] (and [?b :block/page ?p] [?p :block/journal-day ?d]))",
    r#"(or (and [?b :block/refs ?r] [?r :block/name "c"]) (task ?b "NOW"))"#,
    "(not-join [?b] [?b :block/page ?p] [?p :block/journal? true])",
    "(and [?b :block/content ?c] (not [(clojure.string/includes? ?c \"z\")]))",
    "[?p :block/name ?w]",
    "[(= ?w ?v)]",
    "[?b :block/parent ?o]",
    "(mine ?b)",
    "[?b :block/name]",
];

#[test]
fn put_together_at_random() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut draw = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let query = |these: &[&str]| {
        let text = blocks(&these.join(" ")).replace("?from", "20261201");
        (read(&text), text)
    };
    let (mut ran, mut not_run) = (0, 0);
    for _ in 0..200_000 {
        // mostly from the good ones, so that many are accepted
        let n = 1 + draw(6);
        let pool = if draw(4) == 0 { POOL.len() } else { 32 };
        let mut these: Vec<&str> = (0..n).map(|_| POOL[draw(pool)]).collect();
        let (first, text) = query(&these);
        match &first {
            Ok(_) => ran += 1,
            Err(why) => {
                not_run += 1;
                assert!(!why.part.is_empty(), "{text}");
            }
        }
        for i in (1..these.len()).rev() {
            these.swap(i, draw(i + 1));
        }
        let (again, other) = query(&these);
        assert_eq!(again, first, "{text}\n{other}");
    }
    eprintln!("{ran} run, {not_run} not");
    assert!(ran > 20_000 && not_run > 20_000, "{ran} {not_run}");
}

/// The answer, on a thread with little stack, and how long it took.
fn timed(text: String) -> (Result<Query, NotRun>, Duration) {
    let run = move || {
        let begun = Instant::now();
        let found = read(&text);
        (found, begun.elapsed())
    };
    std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap()
}

#[test]
fn hostile_texts() {
    let limit = Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 10 });
    let mut slowest = (Duration::ZERO, String::new());
    let mut run = |name: &str, text: String| {
        let long = text.len() > 20_000;
        let (found, took) = timed(text);
        eprintln!("{name}: {took:?} {:?}", found.as_ref().map(|_| "runs").map_err(|why| why.why));
        // the longest ones are only copied and measured
        if !long {
            assert!(took < limit, "{name}: {took:?}");
            if took > slowest.0 {
                slowest = (took, name.to_owned());
            }
        }
        found
    };
    let too_deep = |found: Result<Query, NotRun>| assert_eq!(found.unwrap_err().why, WhyNotRun::TooDeep);
    let ws = |clauses: &str| blocks(clauses);

    too_deep(run("10000 (", ws(&"(".repeat(10_000))));
    too_deep(run("10000 ( bare", format!("[:find {}", "(".repeat(10_000))));
    too_deep(run("10000 ( in a map", format!("{{:query [:find {}}}", "(".repeat(10_000))));
    for head in ["(not ", "(or "] {
        let text = ws(&format!("{}[?b :block/marker]{}", head.repeat(4_000), ")".repeat(4_000)));
        too_deep(run(head, text));
    }
    // as deep as is read
    let deep = |head: &str, n: usize| {
        ws(&format!("[?b :block/content] {}[?b :block/marker]{}", head.repeat(n), ")".repeat(n)))
    };
    assert!(run("47 not", deep("(not ", 47)).is_ok());
    assert!(run("47 or", deep("(or ", 47)).is_ok());
    assert!(run("47 and in a map", format!("{{:query {}}}", deep("(and ", 47))).is_ok());
    too_deep(run("60 not", deep("(not ", 60)));
    for n in [60, 5_000] {
        let thrown = "#_".repeat(n);
        too_deep(run("#_ in a query", ws(&format!("{thrown} [?b :block/marker]"))));
        too_deep(run("#_ in a map", format!("{{:query {thrown} {}}}", ws("[?b :block/marker]"))));
        too_deep(run("#_ in a list in a map", format!("{{:query [#_[{thrown}]]}}")));
    }
    too_deep(run("250 ( in a map", format!("{{:query [:find {}{}]}}", "(".repeat(250), ")".repeat(250))));

    let or = |inner: &str| format!("(or {})", [inner; 10].join(" "));
    let beside = [(); 10].map(|_| or("(task ?b \"TODO\")")).join(" ");
    assert!(run("ten or beside", ws(&beside)).is_ok());
    let mut within = "(task ?b \"TODO\")".to_owned();
    for _ in 0..10 {
        within = format!("(or {} {within})", ["(task ?b \"TODO\")"; 9].join(" "));
    }
    assert!(run("ten or within each other", ws(&within)).is_ok());
    let thousand = or(&or(&or("(task ?b \"TODO\")")));
    too_deep(run("ten or in each branch, thrice", ws(&thousand)));
    // `or`s that each give a variable a value, so that what is said of it is copied into them
    let gives = |n: usize, branches: usize| {
        let branch = |i: usize| format!("[?b :block/scheduled ?d{i}] ").repeat(branches);
        let each: String = (0..n).map(|i| format!("(or {}) [(< ?d{i} 20261210)] ", branch(i))).collect();
        ws(&each)
    };
    assert!(run("20 or with a test each", gives(20, 3)).is_ok());
    let often = "[?b :block/scheduled ?d] ".repeat(20);
    let tests = "[(< ?d 20261210)] ".repeat(150);
    too_deep(run("many tests copied into many branches", ws(&format!("(or {often}) {tests}"))));
    // each `or` is copied into the branches of the one before it
    let doubled = |n: usize| {
        let ors: String =
            (0..n).map(|i| format!("(or [?b :block/scheduled ?d{i}] [?b :block/deadline ?d{i}]) ")).collect();
        let tests: String = (0..n).map(|i| format!("[(< ?d{i} 20261210)] ")).collect();
        ws(&format!("{ors} (not {tests})"))
    };
    assert!(run("3 or tied by a not", doubled(3)).is_ok());
    too_deep(run("20 or tied by a not", doubled(20)));
    // two `or`s that give one variable a field each would compare the fields
    let twice = r#"(or [?b :block/deadline ?d] [?b :block/scheduled ?d]) "#.repeat(2);
    let found = run("two or of one variable", ws(&twice));
    assert_eq!(found.unwrap_err().why, WhyNotRun::DoesNotFit);
    let single = |n: usize| {
        let each: String = (0..n)
            .map(|i| format!("(or (and [?b :block/scheduled ?d{i}] [?b :block/deadline ?d{}])) ", i + 1))
            .collect();
        ws(&format!("{each} [(< ?d0 20261210)]"))
    };
    let _ = run("199 or of one branch, chained", single(199));
    let _ = run("60 or of one branch, chained", single(60));
    let many: String = (0..99).map(|i| format!("[?b :block/refs ?r{i}] ")).collect();
    assert!(run("99 variables", ws(&many)).is_err(), "more than 20 walks");
    let many: String = (0..99).map(|i| format!("[?b :block/marker ?m{i}] [(= ?m{i} \"TODO\")] ")).collect();
    assert!(run("198 clauses", ws(&many)).is_ok());
    too_deep(run("201 clauses", ws(&"(task ?b \"TODO\") ".repeat(201))));
    let many: String = (0..150).map(|i| format!("[?b :block/marker ?m{i}] ")).collect();
    too_deep(run("150 variables", ws(&many)));
    let inputs = |n: usize| {
        let names: String = (0..n).map(|i| format!("?x{i} ")).collect();
        format!("{{:query [:find (pull ?b [*]) :in $ {names} :where [?b :block/marker]] :inputs [{}]}}", "1 ".repeat(n))
    };
    too_deep(run("5000 inputs", inputs(5_000)));
    too_deep(run("1500 inputs", inputs(1_500)));
    let set: String = (0..900).map(|i| format!("\"p{i}\" ")).collect();
    let uses = "[(contains? ?x ?n)] ".repeat(150);
    too_deep(run(
        "a large set used often",
        format!(
            "{{:query [:find (pull ?b [*]) :in $ ?x :where [?b :block/page ?p] [?p :block/name ?n] {uses}] :inputs [#{{{set}}}]}}"
        ),
    ));
    too_deep(run("10 MB", ws(&"[?b :block/marker _]".repeat(500_000))));
    too_deep(run("10 MB in a map", format!("{{:query {}}}", ws(&"[?b :block/marker _]".repeat(500_000)))));
    let every: String = (0..=0xFFFF).filter_map(char::from_u32).collect();
    let _ = run("all characters", every.clone());
    let _ = run("all characters in a query", ws(&every));
    let chars: Vec<char> = every.chars().collect();
    for piece in chars.chunks(4_000) {
        let piece: String = piece.iter().collect();
        for text in
            [ws(&piece), format!("[{piece}"), format!("{{:query [:find {piece}]}}"), ws(&format!("\"{piece}\""))]
        {
            let _ = timed(text);
        }
    }
    eprintln!("slowest: {} {:?}", slowest.1, slowest.0);
}
