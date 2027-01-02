use super::small::*;
use acts::*;
use page::{Field, GroupBy, LookChange, SortBy, Total, TotalOf, View};

const QUERY: &str = "{{query (task TODO)}}";

fn set(change: LookChange) -> impl Fn(&Graph) -> What {
    move |g| {
        What::SetAnswerLook(SetAnswerLook { page: PAGE, block: g.id(QUERY), of_pages: false, change: change.clone() })
    }
}
/// `before` and `after`: the lines under the query.
fn lines(before: &str, change: LookChange, after: &str) {
    let file = |lines: &str| {
        let lines: String = lines.lines().map(|line| format!("  {line}\n")).collect();
        format!("- {QUERY}\n{lines}\t- under it\n- other\n")
    };
    makes(&file(before), set(change), &file(after));
}
fn of(name: &str) -> Field {
    Field::named(name).unwrap()
}

#[test]
fn each_is_one_line_of_the_block() {
    lines("", LookChange::View(Some(View::Table)), "tine.view:: table");
    lines("tine.view:: table", LookChange::View(Some(View::Excerpts)), "tine.view:: search");
    lines("tine.view:: table", LookChange::View(None), "");
    let sort = |all: &[(&str, bool)]| {
        LookChange::Sort(Some(all.iter().map(|(f, d)| SortBy { field: of(f), descending: *d }).collect()))
    };
    lines("", sort(&[("priority", true), ("page", false)]), "tine.sort:: priority desc; page");
    lines("tine.sort:: cost", sort(&[]), "tine.sort:: ");
    lines("", LookChange::Group(Some(GroupBy::Field(of("cost")))), "tine.group-field:: prop:cost");
    lines("tine.group-field:: state", LookChange::Group(Some(GroupBy::Nothing)), "tine.group-field:: ");
    lines("", LookChange::LargestFirst(Some(true)), "tine.group-order:: count");
    lines("tine.group-order:: count", LookChange::LargestFirst(None), "");
    lines("", LookChange::Sample(Some(10)), "tine.sample:: 10");
    lines("", LookChange::Ways(Some(false)), "tine.breadcrumbs:: false");
    let columns =
        |all: &[&str]| LookChange::Columns { these: Some(all.iter().map(|f| of(f)).collect()), as_logseq: false };
    lines("", columns(&["title", "cost", "prop:state"]), "tine.columns:: title; cost; prop:state");
}

#[test]
fn an_older_line_doesnt_come_back() {
    lines("tine.group-by:: state\ncost:: 5", LookChange::Group(None), "cost:: 5");
    let none = LookChange::Columns { these: None, as_logseq: true };
    lines("query-properties:: [:block :cost]\ntine.fields:: a; b", none.clone(), "");
    lines("tine.fields:: a=number; b=text", none, "tine.fields:: a=number; b=text");
}

#[test]
fn the_columns_of_logseqs_table_stand_in_its_line() {
    let columns =
        |all: &[&str]| LookChange::Columns { these: Some(all.iter().map(|f| of(f)).collect()), as_logseq: true };
    let table = "query-table:: true\n";
    lines(table, columns(&["title", "page", "cost"]), &format!("{table}query-properties:: [:block :page :cost]"));
    lines(table, columns(&["state"]), &format!("{table}tine.columns:: state"));
}

#[test]
fn a_total_that_nobody_can_read_stays() {
    let totals = LookChange::Totals(Some(vec![TotalOf::Count, TotalOf::Field(of("cost"), Total::Average)]));
    lines("tine.col-aggregates:: cost=sum; x=mode", totals, "tine.col-aggregates:: count; cost=avg; x=mode");
    lines("tine.col-aggregates:: cost=sum; x=mode", LookChange::Totals(None), "tine.col-aggregates:: x=mode");
    lines("tine.col-aggregates:: cost=sum", LookChange::Totals(None), "");
}

/// A block can say it for blocks and pages apart; then that line is read, and that one is written.
#[test]
fn it_is_written_where_it_is_read() {
    let view = |view| LookChange::View(view);
    lines("tine.block-view:: table", view(Some(View::Excerpts)), "tine.block-view:: search");
    lines("tine.page-view:: table", view(Some(View::Excerpts)), "tine.page-view:: table\ntine.view:: search");
    lines("tine.view:: search\ntine.block-view:: table", view(None), "");
    lines("tine.block-group-by:: state\ncost:: 5", LookChange::Group(None), "cost:: 5");
}

/// 08: pages and blocks can each have their own view, so a choice for one is never written into the line both read (Q-KEPT-SEARCH (7)).
#[test]
fn columns_of_one_part_leave_those_of_the_other() {
    let shared = "tine.result-kinds:: pages-and-blocks\nquery-table:: true\nquery-properties:: [:block :cost]";
    let after = |start: &str, these: Option<Vec<Field>>| {
        let props: String = start.lines().map(|line| format!("  {line}\n")).collect();
        let mut g = Graph::of(&format!("- {QUERY}\n{props}"));
        g.does(set(LookChange::Columns { these, as_logseq: true })(&g));
        g.text()
    };
    let chosen = after(shared, Some(vec![of("title")]));
    assert!(
        chosen.contains("query-properties:: [:block :cost]\n") && chosen.contains("tine.block-columns:: title\n"),
        "{chosen}"
    );
    let all = after(shared, None);
    assert!(!all.contains("query-properties") && all.contains("tine.page-columns:: title; cost\n"), "{all}");
    let own = after(&format!("{shared}\ntine.page-columns:: state"), None);
    assert!(!own.contains("query-properties") && own.contains("tine.page-columns:: state\n"), "{own}");
}

#[test]
fn only_the_expression_that_was_opened_changes() {
    let edit = |was: Option<&str>, source: &str| LookChange::Expression {
        name: None,
        was: was.map(str::to_owned),
        source: Some(source.into()),
    };
    lines(
        "tine.view:: table\ntine.filter:: true",
        edit(Some("true"), "((cost + '#tag')) >"),
        "tine.view:: table\ntine.filter:: ( (cost + '\\#tag')) >",
    );
    let mut g = Graph::of(&format!("- {QUERY}\n  tine.filter:: false\n"));
    let before = g.text();
    g.refuses(set(edit(Some("true"), "mine"))(&g));
    g.refuses(set(edit(None, "mine"))(&g));
    assert_eq!(g.text(), before);
}

#[test]
fn a_formula_cannot_take_a_reserved_name() {
    let new = |name: &str| LookChange::Expression { name: Some(name.into()), was: None, source: Some("cost +".into()) };
    lines("", new("1-x"), "tine.formula.1-x:: cost +");
    for name in ["", "page", "výdaj", "cost", "hours", "due-date"] {
        let mut g = Graph::of(&format!(
            "- {QUERY}\n  tine.fields:: hours=number\n  tine.columns:: cost\n  tine.formula.Due_Date:: 3\n"
        ));
        let before = g.text();
        g.refuses(set(new(name))(&g));
        assert_eq!(g.text(), before);
    }
}

#[test]
fn a_computed_column_is_chosen_with_the_others_and_goes_from_all_lists() {
    let change = |was: Option<&str>, source: Option<&str>| LookChange::Expression {
        name: Some("fee".into()),
        was: was.map(str::to_owned),
        source: source.map(str::to_owned),
    };
    let chosen = "tine.columns:: title; cost\ntine.formula.fee:: cost * 2";
    lines(
        "tine.columns:: title; cost",
        change(None, Some("cost * 2")),
        &chosen.replace("cost\n", "cost; formula:fee\n"),
    );
    lines("query-table:: true", change(None, Some("2")), "query-table:: true\ntine.formula.fee:: 2");
    lines(
        "tine.columns:: title; formula:fee\ntine.sort:: formula:fee desc; cost\ntine.group-by:: formula.fee\ntine.col-aggregates:: formula:fee=sum; cost=sum\ntine.formula.fee:: 2\ntine.formula.more:: formula.fee + 1",
        change(Some("2"), None),
        "tine.columns:: title\ntine.sort:: cost\ntine.col-aggregates:: cost=sum\ntine.formula.more:: formula.fee + 1",
    );
}
