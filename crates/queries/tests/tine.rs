//! Tine's own query text, as it is read (chapter 08). What each condition finds is tried in `facts`.
use page::{DateKind, Day, Language, Moment, Priority, Settings, State};
use queries::Compared::{AtLeast, AtMost, Is as Same, Less, Like, More};
use queries::Condition::{All, Any, Is, Not, Some as Of};
use queries::Fact::{Dated, Expression, Has, IsDay, IsTag, Links, LinksItself, Name, NameAbove, PageHas, PageSays};
use queries::Fact::{Priority as Prio, Says, Since, State as Task, Tag, Tagged, Text, Value, Words};
use queries::{Around, Asked, Condition, NotRun, Query, Way, WhyLeftOut, WhyNotRun, Worth};
use std::thread;
use std::time::Instant;

fn day(year: u16, month: u8, day: u8) -> Day {
    Day::new(year, month, day).unwrap()
}
fn today() -> Day {
    day(2026, 12, 10)
}
fn midnight(day: Day) -> Moment {
    Moment { day, hour: 0, minute: 0, second: 0 }
}

fn read_at(text: &str, here: Option<&str>, settings: &Settings) -> Result<Query, NotRun> {
    let now = Moment { day: today(), hour: 9, minute: 30, second: 12 };
    Query::read(text, Language::Tine, &Default::default(), None, Asked { now, here, settings })
}
fn read(text: &str) -> Result<Query, NotRun> {
    read_at(text, Some("Here"), &Settings::default())
}
fn accepted(text: &str) -> Query {
    read(text).unwrap_or_else(|refused| panic!("{text}: {refused:?}"))
}
/// The condition of a query for blocks.
fn what(text: &str) -> Condition {
    accepted(&format!("@block and {text}")).what.unwrap()
}
fn of_pages(text: &str) -> Condition {
    accepted(&format!("@page and {text}")).what.unwrap()
}
fn not(this: Condition) -> Condition {
    Not(Box::new(this))
}
fn some(around: Around, this: Condition) -> Condition {
    Of(around, Box::new(this))
}
fn links(name: &str) -> Condition {
    Is(Links(name.into()))
}
fn states(these: &[State]) -> Condition {
    Is(Task(these.to_vec()))
}
fn text(value: &str) -> String {
    value.into()
}
const NEVER: Condition = Any(vec![]);

#[test]
fn blocks_or_pages() {
    let query = accepted("@block");
    assert!(query.of_blocks && query.what.is_none() && query.order.is_empty());
    assert!(!query.each_alone && query.sample.is_none() && query.left_out.is_empty());
    assert!(!accepted("  @PAGE  ").of_blocks);
    let doing = Some(states(&[State::Doing]));
    for text in ["@block task = 'DOING'", "@Block AND Task = 'doing'", "@block and TASK = \"DOING\""] {
        assert_eq!(accepted(text).what, doing, "{text}");
    }
}

#[test]
fn what_binds() {
    let (a, b, c) = (links("a"), links("b"), links("c"));
    assert_eq!(what("not #a and #b or #c"), Any(vec![All(vec![not(a.clone()), b.clone()]), c.clone()]));
    assert_eq!(what("not (#a and #b) or #c"), Any(vec![not(All(vec![a.clone(), b.clone()])), c.clone()]));
    assert_eq!(what("#a or #b and #c"), Any(vec![a.clone(), All(vec![b.clone(), c.clone()])]));
    assert_eq!(what("#a and #b and #c"), All(vec![a.clone(), b, c]));
    assert_eq!(what("((not not #a))"), not(not(a)));
}

#[test]
fn names_of_pages_and_what_is_said_of_them() {
    assert_eq!(what("[[a b]]"), links("a b"));
    assert_eq!(what("#[[two words]]"), links("two words"));
    assert_eq!(what("#a/b"), links("a/b"));
    assert_eq!(what("[[about [[a]]]]"), links("about [[a]]"));
    assert_eq!(what("ref('it''s')"), links("it's"));
    assert_eq!(what("REF([[x]])"), links("x"));
    assert_eq!(what("direct_ref('x')"), Is(LinksItself(text("x"))));
    assert_eq!(what("tag('x')"), Is(Tag(text("x"))));
    assert_eq!(what("page_tag('x')"), Is(Tagged(vec![text("x")])));
    assert_eq!(of_pages("page_tag(#x)"), Is(Tagged(vec![text("x")])));
}

#[test]
fn the_page_in_view() {
    for written in
        ["<% current page %>", "ref('<% Current Page %>')", "ref(<% current page %>)", "[[<% current page %>]]"]
    {
        assert_eq!(what(written), links("Here"), "{written}");
    }
    let named = Is(Name(Same(text("Here"))));
    assert_eq!(of_pages("name = <% current page %>"), named);
    assert_eq!(of_pages("name = '<% current page %>'"), named);
    assert_eq!(what("content like '%<% current page %>%'"), Is(Text(Like(text("%Here%")))));
    let home = Settings { home: Some(text("Start")), ..Settings::default() };
    let asked = |settings| read_at("@block <% current page %>", None, settings).unwrap().what.unwrap();
    assert_eq!(asked(&home), links("Start"));
    assert_eq!(asked(&Settings::default()), links("Dec 10th, 2026"));
}

#[test]
fn alternate_comparisons() {
    assert_eq!(what("content == 'a'"), what("content = 'a'"));
    assert_eq!(what("content <> 'a'"), what("content != 'a'"));
    for op in ["like 'a%'", "regexp 'a'", "between 'a' and 'c'"] {
        assert_eq!(what(&format!("content not {op}")), what(&format!("not (content {op})")));
    }
}

#[test]
fn states_and_priorities_are_lists_of_words() {
    use State::{Canceled, Cancelled, Doing, Done, InProgress, Later, Now, Started, Todo, Wait, Waiting};
    let all = [Todo, Doing, Now, Later, Waiting, Wait, Started, InProgress, Done, Canceled, Cancelled];
    let but_done = [Todo, Doing, Now, Later, Waiting, Wait, Started, InProgress, Canceled, Cancelled];
    assert_eq!(what("task = 'todo'"), states(&[Todo]));
    assert_eq!(what("task != 'DONE'"), states(&but_done));
    assert_eq!(what("task in ('DOING', 'TODO')"), states(&[Todo, Doing]));
    assert_eq!(what("task not in ('DONE')"), not(states(&[Done])));
    assert_eq!(what("task in ()"), states(&[]));
    assert_eq!(what("task < 'DOING'"), states(&[Canceled, Cancelled]));
    assert_eq!(what("task <= 'DOING'"), states(&[Doing, Canceled, Cancelled]));
    assert_eq!(what("task > 'WAITING'"), states(&[]));
    assert_eq!(what("task >= 'waiting'"), states(&[Waiting]));
    assert_eq!(what("task between 'DOING' and 'IN'"), states(&[Doing, Done]));
    assert_eq!(what("task like 'can%'"), states(&[Canceled, Cancelled]));
    assert_eq!(what("task like '%A%T%'"), states(&[Later, Waiting, Wait, Started]));
    assert_eq!(what("task like 'DO'"), states(&[]));
    assert_eq!(what("task is not null"), states(&all));
    assert_eq!(what("task is null"), not(states(&all)));
    assert_eq!(what("priority = 'a'"), Is(Prio(vec![Priority::A])));
    assert_eq!(what("priority < 'C'"), Is(Prio(vec![Priority::A, Priority::B])));
    assert_eq!(what("priority != 'B'"), Is(Prio(vec![Priority::A, Priority::C])));
}

#[test]
fn days() {
    let due = |from, to| Is(Dated(DateKind::Deadline, from, to));
    let (min, max) = (Day::MIN, Day::MAX);
    assert_eq!(what("deadline < today"), due(min, day(2026, 12, 9)));
    assert_eq!(what("deadline <= TODAY"), due(min, today()));
    assert_eq!(what("deadline > yesterday"), due(today(), max));
    assert_eq!(what("deadline >= tomorrow"), due(day(2026, 12, 11), max));
    assert_eq!(what("deadline = '+7d'"), due(day(2026, 12, 17), day(2026, 12, 17)));
    assert_eq!(what("deadline = -1w"), due(day(2026, 12, 3), day(2026, 12, 3)));
    assert_eq!(what("deadline between 2026-01-31 and '2026-02-01'"), due(day(2026, 1, 31), day(2026, 2, 1)));
    assert_eq!(what("deadline between today and yesterday"), NEVER);
    assert_eq!(what("deadline < 0000-01-01"), NEVER);
    assert_eq!(what("deadline > '9999-12-31'"), NEVER);
    let around = Any(vec![due(min, day(2026, 12, 9)), due(day(2026, 12, 11), max)]);
    assert_eq!(what("deadline != today"), around);
    assert_eq!(what("deadline not in (today)"), not(due(today(), today())));
    let both = Any(vec![due(today(), today()), due(day(2026, 12, 11), day(2026, 12, 11))]);
    assert_eq!(what("deadline in (today, tomorrow)"), both);
    assert_eq!(what("deadline not in (today, tomorrow)"), not(both));
    assert_eq!(what("deadline is not null"), due(min, max));
    assert_eq!(what("deadline is null"), not(due(min, max)));
    assert_eq!(what("scheduled = [[Jan 31st, 2026]]"), {
        Is(Dated(DateKind::Scheduled, day(2026, 1, 31), day(2026, 1, 31)))
    });
    assert_eq!(of_pages("day >= '2026-12-09'"), Is(IsDay(day(2026, 12, 9), max)));
    assert_eq!(what("page.day = today"), Is(IsDay(today(), today())));
}

#[test]
fn journals_and_tags_are_true_or_not() {
    let journal = Is(IsDay(Day::MIN, Day::MAX));
    assert_eq!(of_pages("journal"), journal);
    assert_eq!(of_pages("journal = TRUE"), journal);
    assert_eq!(of_pages("journal = false"), not(journal.clone()));
    assert_eq!(of_pages("journal != false"), not(not(journal.clone())));
    assert_eq!(what("not page.journal"), not(journal));
    assert_eq!(of_pages("used_as_tag"), Is(IsTag));
    assert_eq!(what("page.used_as_tag = false"), not(Is(IsTag)));
}

#[test]
fn a_day_of_making_means_all_of_it() {
    let since =
        |from: Option<Day>, to: Option<Day>| Is(Since("created-at".into(), from.map(midnight), to.map(midnight)));
    let (first, next) = (day(2026, 1, 31), day(2026, 2, 1));
    assert_eq!(what("created_at = '2026-01-31'"), since(Some(first), Some(next)));
    assert_eq!(what("created_at <= '2026-01-31'"), since(None, Some(next)));
    assert_eq!(what("created_at < '2026-01-31'"), since(None, Some(first)));
    assert_eq!(what("created_at > '2026-01-31'"), since(Some(next), None));
    assert_eq!(what("created_at >= '2026-01-31'"), since(Some(first), None));
    assert_eq!(what("created_at != '2026-01-31'"), Any(vec![since(None, Some(first)), since(Some(next), None)]));
    assert_eq!(what("created_at between '2026-01-31' and '2026-01-31'"), since(Some(first), Some(next)));
    assert_eq!(what("created_at is null"), not(since(None, None)));
    let changed = Is(Since("last-modified-at".into(), Some(midnight(today())), None));
    assert_eq!(what("last_modified_at >= today"), changed);
}

#[test]
fn names_and_content() {
    let name = |said| Is(Name(said));
    assert_eq!(of_pages("name = 'Garden'"), name(Same(text("Garden"))));
    assert_eq!(of_pages("name != 'Garden'"), not(name(Same(text("Garden")))));
    assert_eq!(of_pages("name like 'She%'"), name(Like(text("She%"))));
    assert_eq!(what("page.name = [[Garden]]"), name(Same(text("Garden"))));
    let above = |said| Is(NameAbove(said));
    assert_eq!(of_pages("namespace = 'Shed'"), above(Same(text("Shed"))));
    let there = above(Like(text("%")));
    assert_eq!(of_pages("namespace != 'Shed'"), All(vec![there.clone(), not(above(Same(text("Shed"))))]));
    assert_eq!(of_pages("namespace is null"), not(there.clone()));
    assert_eq!(of_pages("namespace is not null"), there);
    let content = |said| Is(Text(said));
    assert_eq!(what("content = 'x'"), content(Same(text("x"))));
    assert_eq!(what("content not in ('x', 'y')"), not(Any(vec![content(Same(text("x"))), content(Same(text("y")))])));
    assert_eq!(what("content match 'a OR -b \"c d\"'"), Is(Words(text("a OR -b \"c d\""))));
    assert_eq!(what("content regexp '^x+$'"), Is(Expression(text("^x+$"))));
    assert_eq!(what("content is null"), not(All(vec![])));
    assert_eq!(what("content > 'b'"), content(More(Worth::Text(text("b")))));
}

#[test]
fn properties() {
    let says = |said| Is(Says("some-key".into(), said));
    let has = Is(Has("some-key".into()));
    assert_eq!(what("prop('Some_Key')"), has);
    assert_eq!(what("prop('some key') is not null"), has);
    assert_eq!(what("prop('some-key') is null"), not(has.clone()));
    assert_eq!(what("prop('some-key') = 'A b'"), says(Same(text("A b"))));
    assert_eq!(what("prop('some-key') = 5"), says(Same(text("5"))));
    assert_eq!(what("prop('some-key') = [[Ada]]"), says(Same(text("Ada"))));
    assert_eq!(what("prop('some-key') = today"), says(Same(text("2026-12-10"))));
    assert_eq!(what("prop('some-key') = '+7d'"), says(Same(text("2026-12-17"))));
    assert_eq!(what("prop('some-key') = 'today'"), says(Same(text("today"))));
    assert_eq!(what("prop('some-key') != 'x'"), All(vec![has.clone(), not(says(Same(text("x"))))]));
    let either = Any(vec![says(Same(text("x"))), says(Same(text("y")))]);
    assert_eq!(what("prop('some-key') in ('x', 'y')"), either);
    assert_eq!(what("prop('some-key') not in ('x', 'y')"), not(either));
    assert_eq!(what("prop('some-key') like 'a%'"), says(Like(text("a%"))));
    let cases = [
        ("> 100", More(Worth::Number(100.0))),
        (">= -1.5", AtLeast(Worth::Number(-1.5))),
        ("< '100'", Less(Worth::Number(100.0))),
        ("<= today", AtMost(Worth::Day(today()))),
        ("< '2026-01-31'", Less(Worth::Day(day(2026, 1, 31)))),
        ("< 2026-01-31", Less(Worth::Day(day(2026, 1, 31)))),
        ("< '+1d'", Less(Worth::Day(day(2026, 12, 11)))),
        ("< [[Jan 31st, 2026]]", Less(Worth::Day(day(2026, 1, 31)))),
        ("< 'today'", Less(Worth::Text(text("today")))),
        ("< 'Jan'", Less(Worth::Text(text("Jan")))),
    ];
    for (written, wanted) in cases {
        assert_eq!(what(&format!("prop('some-key') {written}")), says(wanted), "{written}");
    }
    let ends = All(vec![Is(Value(AtLeast(Worth::Number(1.0)))), Is(Value(AtMost(Worth::Number(2.0))))]);
    let between = some(Around::Values("some-key".into()), ends.clone());
    assert_eq!(what("prop('some-key') between 1 and 2"), between);
    let of_page = some(Around::ValuesOfPage("k".into()), ends);
    assert_eq!(of_pages("page_prop('k') between 1 and 2"), of_page);
    assert_eq!(what("page_prop('k') between 1 and 2"), of_page);
    assert_eq!(what("page_prop('k')"), Is(PageHas("k".into())));
    assert_eq!(of_pages("page_prop('k') = 'v'"), Is(PageSays("k".into(), Same(text("v")))));
}

#[test]
fn what_is_around() {
    let todo = states(&[State::Todo]);
    assert_eq!(what("any(children, task = 'TODO')"), some(Around::Children, todo.clone()));
    assert_eq!(what("none(parent, task = 'TODO')"), not(some(Around::Parent, todo.clone())));
    assert_eq!(what("every(ancestors, task = 'TODO')"), not(some(Around::Above, not(todo.clone()))));
    assert_eq!(what("ANY(Descendants, #a or #b)"), some(Around::Below, Any(vec![links("a"), links("b")])));
    let named = Is(Name(Same(text("x"))));
    assert_eq!(what("any(direct_refs, name = 'x')"), some(Around::PagesItLinksTo, named.clone()));
    assert_eq!(of_pages("any(blocks, task = 'TODO')"), some(Around::Blocks, todo));
    assert_eq!(of_pages("any(links, name = 'x')"), some(Around::LinksTo, named.clone()));
    assert_eq!(of_pages("any(linked_by, name = 'x')"), some(Around::LinkedFrom, named.clone()));
    assert_eq!(what("any(children, page.name = 'x')"), some(Around::Children, named));
    let value = |said| Is(Value(said));
    let of_k = |this| some(Around::Values("k".into()), this);
    assert_eq!(what("any(prop('K'), value = 'v')"), of_k(value(Same(text("v")))));
    assert_eq!(what("any(prop('k'), value != 'v')"), of_k(not(value(Same(text("v"))))));
    let big = value(More(Worth::Number(1.0)));
    assert_eq!(what("every(prop('k'), value > 1 or not value like 'a')"), {
        not(of_k(not(Any(vec![big, not(value(Like(text("a"))))]))))
    });
    let tags = some(Around::ValuesOfPage("tags".into()), value(Same(text("v"))));
    assert_eq!(of_pages("any(page_prop('tags'), value in ('v'))"), tags);
    assert_eq!(what("any(page_prop('tags'), value = 'v')"), tags);
}

#[test]
fn near() {
    let named = |name: &str| Is(Name(Same(name.into())));
    let within = |steps, way, seed| some(Around::Within(steps, way), seed);
    assert_eq!(of_pages("near([[a]], 2)"), within(2, Way::Both, named("a")));
    assert_eq!(of_pages("near('a', 0, 'out')"), within(0, Way::Out, named("a")));
    assert_eq!(of_pages("near(<% current page %>, 20, 'IN')"), within(20, Way::In, named("Here")));
    let seed = Any(vec![Is(NameAbove(Same(text("x")))), Is(IsTag)]);
    assert_eq!(of_pages("near((namespace = 'x' or used_as_tag), 1)"), within(1, Way::Both, seed));
}

fn left_out(text: &str) -> (Option<Condition>, Vec<String>) {
    let query = accepted(text);
    assert!(query.left_out.iter().all(|part| part.why == WhyLeftOut::SwitchedOff), "{text}");
    (query.what, query.left_out.into_iter().map(|part| part.part).collect())
}

#[test]
fn what_is_switched_off() {
    let (a, b) = (links("a"), links("b"));
    let both = Some(All(vec![a.clone(), b.clone()]));
    let parts = |parts: &[&str]| parts.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    let cases = [
        ("@block and off(#x) and #a and #b", both.clone(), "#x"),
        ("@block and #a and off( #x ) and #b", both.clone(), "#x"),
        ("@block and #a and #b and OFF(#x)", both.clone(), "#x"),
        ("@block off(#x) and #a and #b", both.clone(), "#x"),
        ("@block and #a or off(#x)", Some(a.clone()), "#x"),
        ("@block and off(#x) or #a", Some(a.clone()), "#x"),
        ("@block and #a or off(#x) and #b", Some(Any(vec![a.clone(), b.clone()])), "#x"),
        ("@block and not off(#x) and #a", Some(a.clone()), "#x"),
        ("@block and (off(#x)) and #a", Some(a.clone()), "#x"),
        ("@block and any(children, off(#x)) and #a", Some(a.clone()), "#x"),
        ("@block and off(#a and off(nonsense + 1) or ((')')))", None, "#a and off(nonsense + 1) or ((')'))"),
        ("@block off(#x)", None, "#x"),
        ("@block and off(raw_hex('syntax', '29'))", None, "raw_hex('syntax', '29')"),
        ("@block\nand #a\n-- and #x (\nand #b", both.clone(), "and #x ("),
        ("@block and #a\n  -- #x\nand #b", both.clone(), "#x"),
        ("@block and #a and\n-- #x\n#b", both.clone(), "#x"),
        ("-- #x\n@block #a", Some(a.clone()), "#x"),
        ("@block\n-- #x", None, "#x"),
        ("@block and #a off(and #x)", Some(a.clone()), "and #x"),
    ];
    for (text, wanted, part) in cases {
        assert_eq!(left_out(text), (wanted, parts(&[part])), "{text}");
    }
    assert_eq!(left_out("@page off(near) and near(off([[a]]), 1)"), (None, parts(&["near", "[[a]]"])));
    assert_eq!(left_out("@block and off(a) and off(b)"), (None, parts(&["a", "b"])));
    assert_eq!(what("content = '\n-- x'"), Is(Text(Same(text("\n-- x")))));
}

#[test]
fn a_result_under_a_result_stands_alone_if_the_options_say_so() {
    let alone = |options: &str| read(&format!("@block task = 'TODO' {options}")).unwrap().each_alone;
    assert!(alone("{:remove-block-children? false}"));
    assert!(!alone("{:remove-block-children? true}") && !alone("{:collapsed? true}") && !alone(""));
}

#[test]
fn an_options_map_behind() {
    let todo = Some(states(&[State::Todo]));
    for text in ["@block task = 'TODO' {:title \"a } b {\" :collapsed? true}", "@block task = 'TODO' {} "] {
        assert_eq!(accepted(text).what, todo, "{text}");
    }
    assert_eq!(what("content = '{x}'"), Is(Text(Same(text("{x}")))));
    assert_eq!(what("content = \"{x\" {:a 1}"), Is(Text(Same(text("{x")))));
    let refused = |text: &str| read(text).unwrap_err();
    let not_run = |part: &str, why| NotRun { part: part.into(), why };
    assert_eq!(refused("@block #a {:title \"b\""), not_run("{:title \"b\"", WhyNotRun::NotWhole));
    assert_eq!(refused("@block #a {:a 1} and #b"), not_run("and #b", WhyNotRun::DoesNotFit));
    assert_eq!(refused("@block #a {} ] and #b {}"), not_run("] and #b {}", WhyNotRun::DoesNotFit));
}

#[test]
fn the_smallest_wrong_part_is_named() {
    use WhyNotRun::{DoesNotFit as Fit, NotKnown as Unknown, NotWhole as Whole};
    let cases = [
        ("", "", Whole),
        ("task = 'TODO'", "task = 'TODO'", Whole),
        ("@blocks and #a", "@blocks and #a", Whole),
        ("@block and", "and", Whole),
        ("@block or #a", "or", Fit),
        ("@block and #a and", "and", Whole),
        ("@block and task = 'TODO' and nonsense = 1", "nonsense", Unknown),
        ("@block and nonsense(1)", "nonsense", Unknown),
        ("@block and upper(content) = 'X'", "upper", Unknown),
        ("@block and case", "case", Unknown),
        ("@page and task = 'TODO'", "task", Fit),
        ("@page and #a", "#a", Fit),
        ("@page and tag('a')", "tag", Fit),
        ("@page and prop('a')", "prop", Fit),
        ("@block and name = 'a'", "name", Fit),
        ("@block and near([[a]], 1)", "near", Fit),
        ("@block and value = 1", "value", Fit),
        ("@page and page.name = 'a'", "page.name", Fit),
        ("@block and page.content = 'a'", "page.content", Unknown),
        ("@page and any(links, task = 'TODO')", "task", Fit),
        ("@block and any(links, name = 'a')", "links", Fit),
        ("@page and any(children, #a)", "children", Fit),
        ("@block and any(prop('k'), content = 'a')", "content", Fit),
        ("@block and any(cousins, #a)", "cousins", Unknown),
        ("@block and any(task, #a)", "task", Fit),
        ("@block and any(children)", "any(children)", Fit),
        ("@block and any(children, #a, #b)", "any(children, #a, #b)", Fit),
        ("@block and tag('a', 'b')", "tag('a', 'b')", Fit),
        ("@block and prop()", "prop()", Fit),
        ("@block and tag(5)", "5", Fit),
        ("@block and tag('')", "''", Fit),
        ("@page and near([[a]], 21)", "21", Fit),
        ("@page and near([[a]], -1)", "-1", Fit),
        ("@page and near([[a]], 1.5)", "1.5", Fit),
        ("@page and near([[a]])", "near([[a]])", Fit),
        ("@page and near(name = 'a', 1)", "name", Fit),
        ("@page and near([[a]], 1, 'up')", "'up'", Unknown),
        ("@block and task = 'TOOD'", "'TOOD'", Unknown),
        ("@block and task in ('TODO', 'x')", "'x'", Unknown),
        ("@block and priority != 'D'", "'D'", Unknown),
        ("@block and task match 'x'", "match", Fit),
        ("@block and deadline like 'x'", "like", Fit),
        ("@block and deadline = 'soon'", "'soon'", Fit),
        ("@block and deadline = now", "now", Unknown),
        ("@block and deadline = -2h", "-2h", Fit),
        ("@block and content like 5", "5", Fit),
        ("@block and content = null", "null", Fit),
        ("@block and content = hello", "hello", Unknown),
        ("@block and content = 5x", "5x", Unknown),
        ("@block and content + 1", "+", Unknown),
        ("@block and content = 'a' + 1", "+", Unknown),
        ("@block and content || 'a'", "||", Unknown),
        ("@block and 'částka' + 1", "'částka'", Fit),
        ("@block and částka = 1", "částka", Unknown),
        ("@block and content = 'částka' čeho", "čeho", Unknown),
        ("@block and task", "task", Whole),
        ("@block and task and #a", "task", Whole),
        ("@block and task 'TODO'", "'TODO'", Fit),
        ("@block and task =", "=", Whole),
        ("@block and task between 'a'", "'a'", Whole),
        ("@block and task is", "is", Whole),
        ("@block and task in ('TODO',)", ")", Whole),
        ("@block and ()", ")", Whole),
        ("@block and (#a", "(#a", Whole),
        ("@block and #a)", ")", Whole),
        ("@block and content = 'abc", "'abc", Whole),
        ("@block and [[abc", "[[abc", Whole),
        ("@block and <% today %>", "<% today %>", Unknown),
        ("@block and #a #b", "#b", Fit),
        ("@block and journal = 1", "journal", Fit),
        ("@page and journal = 1", "1", Fit),
        ("@block and raw_hex('x', '00')", "'x'", Unknown),
        ("@block and raw_hex('syntax', 'zz')", "'zz'", Fit),
        ("@block and raw_hex('syntax', '2')", "'2'", Fit),
        ("@block and raw_hex('syntax', 'c4')", "'c4'", Fit),
        ("@block and raw_hex('syntax')", "raw_hex('syntax')", Fit),
    ];
    for (text, part, why) in cases {
        assert_eq!(read(text), Err(NotRun { part: part.into(), why }), "{text}");
    }
}

#[test]
fn a_part_kept_in_code_refuses_the_query() {
    use WhyNotRun::{DoesNotFit, NotKnown, NotWhole, TooDeep};
    let kinds = [("syntax", NotWhole), ("unknown_head", NotKnown), ("unknown_ident", NotKnown)];
    let more = [("not_applicable", DoesNotFit), ("depth", TooDeep), ("size", TooDeep)];
    for (kind, why) in kinds.into_iter().chain(more) {
        // `č}` in UTF-8
        let text = format!("@block and #a or raw_hex('{kind}', 'C48D7d')");
        assert_eq!(read(&text), Err(NotRun { part: "č}".into(), why }), "{kind}");
    }
    let as_value = read("@block and content = raw_hex('syntax', '7d')");
    assert_eq!(as_value, Err(NotRun { part: "}".into(), why: NotWhole }));
}

#[test]
fn the_limits() {
    let too_deep = |text: &str| read(text).err().map(|refused| refused.why) == Some(WhyNotRun::TooDeep);
    let nested = |n: usize| format!("@block {}#a{}", "(".repeat(n), ")".repeat(n));
    assert!(!too_deep(&nested(50)) && too_deep(&nested(51)));
    let negated = |n: usize| format!("@block {}#a", "not ".repeat(n));
    assert!(!too_deep(&negated(50)) && too_deep(&negated(51)));
    let mixed = |n: usize| format!("@block not {}#a{}", "any(children, ".repeat(n), ")".repeat(n));
    assert!(!too_deep(&mixed(49)) && too_deep(&mixed(50)));
    let parts = |n: usize| format!("@block{}", " #a and".repeat(n / 2)) + " #a";
    assert!(!too_deep(&parts(998)) && too_deep(&parts(1000)));
    let long = |n: usize| format!("@block and content = '{}'", "a".repeat(n - 23));
    assert!(!too_deep(&long(10_000)) && too_deep(&long(10_001)));
    // more than so many conditions that lead to other pages
    let walks = |n: usize| format!("@page{}", " any(links, journal) and".repeat(n)) + " journal";
    assert!(!too_deep(&walks(20)) && too_deep(&walks(21)));
}

/// On a thread as small as the smallest there is; the slowest, with how long it took.
#[test]
fn hostile_texts() {
    let texts = || -> Vec<(&'static str, String)> {
        let chars: String = (0..=0xFFFF).filter_map(char::from_u32).collect();
        let fill = |start: &str, piece: &str| {
            let mut text = start.to_owned();
            while text.len() + piece.len() <= 10_000 {
                text.push_str(piece);
            }
            text
        };
        vec![
            ("brackets", "(".repeat(10_000)),
            ("brackets behind", format!("@block {}", "(".repeat(9_000))),
            ("nots", format!("@block {}", "not ".repeat(5_000))),
            ("any", format!("@block {}", "any(children, ".repeat(700))),
            ("every", format!("@block {}#a{}", "every(children, ".repeat(49), ")".repeat(49))),
            ("differs", fill("@block #a", " and prop('a') != 1")),
            ("a quote", "'".into()),
            ("quotes", "'".repeat(9_999)),
            ("10 MB", "a".repeat(10 << 20)),
            ("10 MB behind", format!("@block {}", "a".repeat(10 << 20))),
            ("one word", fill("@block ", "a")),
            ("links open", fill("@block ", "[[")),
            ("links in links", fill("@block ", "[[") + "]]"),
            ("percent signs", fill("@block ", "<%")),
            ("here", fill("@block content = '", "<% current page %>") + "'"),
            ("offs", fill("@block", " off()")),
            ("off brackets", fill("@block off(", "(")),
            ("off quotes", fill("@block off(", " 'a'")),
            ("comments", fill("@block", "\n-- (")),
            ("dashes", fill("@block ", "-")),
            ("digits", fill("@block prop('a') = ", "9")),
            ("like", fill("@block task like '", "%") + "'"),
            ("maps", fill("@block {", "#_")),
            ("maps in maps", fill("@block ", "{#_")),
            ("map rows", fill("@block {:a ", "[")),
            ("map tags", fill("@block {:a ", "#a ")),
            ("all characters", chars.clone()),
            ("all characters behind", format!("@block content = '{chars}'")),
            ("letters of many bytes", fill("@block ", "č ")),
        ]
    };
    let run = move || {
        let mut slowest = ("", std::time::Duration::ZERO);
        for (name, text) in texts() {
            let from = Instant::now();
            let _ = read_at(&text, Some(&"long name ".repeat(25)), &Settings::default());
            let took = from.elapsed();
            if took > slowest.1 {
                slowest = (name, took);
            }
        }
        // every run of all characters in pieces that are short enough to be read
        for from in (0..=0x10_FF00_u32).step_by(256).filter(|from| *from <= 0xFFFF) {
            let piece: String = (from..from + 256).filter_map(char::from_u32).collect();
            for text in [format!("@block {piece}"), format!("@block content = '{piece}' and {piece}")] {
                let _ = read(&text);
            }
        }
        println!("slowest hostile text: {} {:?}", slowest.0, slowest.1);
        if !cfg!(debug_assertions) {
            assert!(slowest.1.as_micros() < 5_000, "{slowest:?}");
        }
    };
    thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap();
}

/// The same numbers each time.
struct Chance(u64);
impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn of<'a>(&mut self, these: &[&'a str]) -> &'a str {
        these[self.below(these.len())]
    }
}

const PIECES: &[&str] = &[
    "@block",
    "@page",
    "and",
    "or",
    "not",
    "in",
    "like",
    "is",
    "null",
    "between",
    "match",
    "regexp",
    "true",
    "today",
    "content",
    "task",
    "priority",
    "deadline",
    "created_at",
    "name",
    "journal",
    "day",
    "namespace",
    "page.name",
    "value",
    "ref",
    "tag",
    "prop",
    "page_prop",
    "any",
    "every",
    "none",
    "near",
    "off",
    "raw_hex",
    "children",
    "links",
    "blocks",
    "(",
    ")",
    ",",
    "=",
    "!=",
    "<",
    ">=",
    "'TODO'",
    "'a'",
    "'",
    "\"",
    "5",
    "-7d",
    "2026-01-31",
    "[[a]]",
    "#b",
    "[[",
    "<% current page %>",
    "<%",
    "-- ",
    "\n",
    "{",
    "}",
    "+",
    "č",
    "%",
    "'out'",
    "'syntax'",
    "'c48d'",
];
const LEAVES: &[&str] = &[
    "#a",
    "[[b c]]",
    "task = 'TODO'",
    "priority < 'C'",
    "deadline != today",
    "prop('k') between 1 and 2",
    "content match 'x'",
    "page.journal",
    "ref(<% current page %>)",
    "off(x + 1)",
    "page_prop('k') != 'v'",
    "any(prop('k'), value > 2)",
    "tag('t')",
    "content not in ('a', 'b')",
];

/// How tightly what was made holds together: `or`, `and`, then what needs no brackets anywhere.
const OR: u8 = 1;
const AND: u8 = 2;
const ONE: u8 = 3;

/// A condition with no brackets but those it needs, the same with a pair round every condition, and how it holds.
fn made(chance: &mut Chance, depth: usize) -> (String, String, u8) {
    let in_brackets = |text: String, needed: bool| if needed { format!("({text})") } else { text };
    let (plain, bracketed, holds) = match if depth > 3 { 0 } else { chance.below(7) } {
        kind @ (1 | 2) => {
            let (word, holds) = if kind == 1 { ("and", AND) } else { ("or", OR) };
            let ((a, x, i), (b, y, j)) = (made(chance, depth + 1), made(chance, depth + 1));
            let (a, b) = (in_brackets(a, i <= holds), in_brackets(b, j <= holds));
            (format!("{a} {word} {b}"), format!("{x} {word} {y}"), holds)
        }
        3 => {
            let (a, x, i) = made(chance, depth + 1);
            (format!("not {}", in_brackets(a, i < ONE)), format!("not {x}"), ONE)
        }
        4 => {
            let (a, x, _) = made(chance, depth + 1);
            (format!("({a})"), format!("({x})"), ONE)
        }
        5 => {
            let call = chance.of(&["any(children, ", "every(ancestors, ", "none(parent, "]);
            let (a, x, _) = made(chance, depth + 1);
            (format!("{call}{a})"), format!("{call}{x})"), ONE)
        }
        _ => {
            let leaf = chance.of(LEAVES);
            (leaf.to_owned(), leaf.to_owned(), ONE)
        }
    };
    (plain, format!("({bracketed})"), holds)
}

#[test]
fn texts_put_together_by_chance() {
    let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
    let mut accepted_ones = 0;
    for _ in 0..200_000 {
        let start = chance.of(&["@block ", "@page ", ""]);
        let text =
            (0..chance.below(12)).fold(start.to_owned(), |text, _| text + chance.of(PIECES) + chance.of(&[" ", ""]));
        let Ok(query) = read(&text) else { continue };
        accepted_ones += 1;
        // what was accepted stands in brackets as it did without
        let lower = text.to_lowercase();
        let Some(word) = ["@block", "@page"].into_iter().find(|word| lower.starts_with(word)) else { continue };
        if text.contains(['{', '\n']) || text.contains("-- ") {
            continue;
        }
        let from = word.len();
        let rest = text[from..].trim();
        let rest = if rest.to_lowercase().starts_with("and") { rest[3..].trim() } else { rest };
        if query.what.is_some() && query.left_out.is_empty() {
            let again = format!("{} and ({rest})", &text[..from]);
            assert_eq!(read(&again).map(|q| q.what), Ok(query.what), "{text} | {again}");
        }
    }
    assert!(accepted_ones > 1_000, "{accepted_ones}");
    let mut whole = 0;
    for _ in 0..20_000 {
        let (plain, bracketed, _) = made(&mut chance, 0);
        let plain = read(&format!("@block and {plain}"));
        let bracketed = read(&format!("@block and {bracketed}"));
        let Ok(plain) = plain else { continue };
        whole += 1;
        assert_eq!(Ok(plain), bracketed);
    }
    assert!(whole > 15_000, "{whole}");
}
