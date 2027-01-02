//! Formulas, filters and totals (chapter 09): the cases of `fixtures/formulas`, then the chapter sentence by sentence.
#![allow(clippy::disallowed_types)]

use facts::formula::{Value, View, in_cell, value};
use facts::totals::total;
use page::Total;
use page::{Day, Moment, PropertyName, formula};
use serde_json::Value as Json;
use std::collections::HashMap;

const DAY_TITLE: &str = "MMM do, yyyy";
type Row<'a> = &'a [(&'a str, &'a str)];

/// Thursday, 10 December 2026, 14:30.
fn now() -> Moment {
    Moment { day: Day::new(2026, 12, 10).unwrap(), hour: 14, minute: 30, second: 0 }
}

fn said(value: &Value) -> String {
    match value {
        Value::Number(n) => format!("{n}"),
        Value::Text(text) => format!("'{text}'"),
        Value::Bool(yes) => format!("{yes}"),
        Value::Date { at, has_time: false } => at.day.as_said("yyyy-MM-dd"),
        Value::Date { at, .. } => format!("{} {:02}:{:02}", at.day.as_said("yyyy-MM-dd"), at.hour, at.minute),
        Value::List(all) => format!("[{}]", all.join("|")),
        Value::Nothing => "nothing".into(),
    }
}

/// As the table will hand them in: `tags` is there always.
fn cell(row: Row, name: &PropertyName) -> Value {
    let text = row.iter().find(|(n, _)| PropertyName::of(n) == *name).map(|(_, text)| *text);
    match name.as_page() {
        "tags" => {
            Value::List(text.unwrap_or_default().split(", ").filter(|t| !t.is_empty()).map(String::from).collect())
        }
        "state" | "priority" => text.map_or(Value::Nothing, |t| Value::Text(t.into())),
        _ => in_cell(text.unwrap_or_default(), DAY_TITLE),
    }
}

fn worked_out(text: &str, row: Row, formulas: &[(&str, &str)]) -> String {
    let formulas = formulas.iter().map(|(name, text)| (PropertyName::of(name), formula::read(text))).collect();
    match formula::read(text) {
        Ok(read) => value(&read, &View { now: now(), formulas: &formulas }, &|name| Some(cell(row, name)))
            .map_or_else(|_| "error".into(), |value| said(&value)),
        Err(_) => "error".into(),
    }
}

/// Nothing if it doesn't say yes or no of each.
fn kept(rows: usize, says: impl Fn(usize) -> Option<Value>) -> Option<Vec<usize>> {
    let all = (0..rows).map(|n| if let Some(Value::Bool(yes)) = says(n) { Some((n, yes)) } else { None });
    Some(all.collect::<Option<Vec<_>>>()?.into_iter().filter(|(_, yes)| *yes).map(|(n, _)| n).collect())
}

fn fixture(name: &str) -> Json {
    let path = format!("{}/../../fixtures/formulas/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// What a fixture says, as `said` has it.
fn expected(result: &Json) -> String {
    let (kind, what) = result.as_object().unwrap().iter().next().unwrap();
    match (kind.as_str(), what) {
        ("text", Json::String(text)) => format!("'{text}'"),
        ("date", Json::String(day)) => day.clone(),
        ("number" | "bool", what) => what.to_string(),
        ("nothing" | "error", _) => kind.clone(),
        _ => panic!("{result}"),
    }
}

fn texts_of(all: &Json) -> Vec<(&str, &str)> {
    all.as_object().map(|all| all.iter().map(|(k, v)| (k.as_str(), v.as_str().unwrap())).collect()).unwrap_or_default()
}

#[test]
fn empty_cells_keep_filters_working() {
    assert_eq!(worked_out("!owner.lower().contains('ann')", &[], &[]), "true");
    assert_eq!(worked_out("owner.length", &[], &[]), "nothing");
}

#[test]
fn arithmetic_and_totals_agree() {
    assert_eq!(worked_out("0.1 + 0.2 == 0.3", &[], &[]), "true");
    let cells = [Value::Number(0.1), Value::Number(0.2)];
    assert_eq!(total(Total::Sum, &cells), (Value::Number(0.3), 0));
    assert_eq!(total(Total::Average, &cells), (Value::Number(0.15), 0));
}

#[test]
fn fixture_expressions() {
    let all = fixture("expressions.json");
    assert_eq!(all["today"], "2026-12-10");
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() >= 80);
    for case in cases {
        let mut cells = case["row"].clone();
        let tags =
            cells["tags"].as_array().map(|all| all.iter().map(|t| t.as_str().unwrap()).collect::<Vec<_>>().join(", "));
        if let Some(tags) = tags {
            cells["tags"] = tags.into();
        }
        let properties = cells.as_object_mut().unwrap().remove("properties").unwrap_or_default();
        let row = [texts_of(&cells), texts_of(&properties)].concat();
        let found = worked_out(case["formula"].as_str().unwrap(), &row, &texts_of(&case["formulas"]));
        assert_eq!(found, expected(&case["result"]), "{case}");
    }
}

#[test]
fn fixture_filters() {
    let all = fixture("filters.json");
    let rows: Vec<_> = all["rows"].as_array().unwrap().iter().map(texts_of).collect();
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() >= 5);
    for case in cases {
        let filter = formula::read(case["filter"].as_str().unwrap()).unwrap();
        let view = View { now: now(), formulas: &HashMap::new() };
        let is_known = |name: &PropertyName| rows.iter().flatten().any(|(n, _)| PropertyName::of(n) == *name);
        let found =
            kept(rows.len(), |n| value(&filter, &view, &|name| is_known(name).then(|| cell(&rows[n], name))).ok());
        assert_eq!(found.is_none(), case["why"].is_string(), "{case}");
        let found = found.unwrap_or_else(|| (0..rows.len()).collect());
        assert_eq!(
            Json::from(
                found.iter().map(|n| rows[*n].iter().find(|(name, _)| *name == "item").unwrap().1).collect::<Vec<_>>()
            ),
            case["kept"],
            "{case}"
        );
    }
}

#[test]
fn fixture_totals() {
    let cases = fixture("column-totals.json");
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 12);
    for case in cases {
        let cells: Vec<_> =
            case["values"].as_array().unwrap().iter().map(|v| in_cell(v.as_str().unwrap(), DAY_TITLE)).collect();
        let (found, _) = total(Total::named(case["function"].as_str().unwrap()).unwrap(), &cells);
        assert_eq!(said(&found), case["result"].as_str().map_or(case["result"].to_string(), String::from), "{case}");
    }
}

fn check(cases: &[(&str, Row, &str)]) {
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|(text, row, expected)| {
            let found = worked_out(text, row, &[]);
            (found != *expected).then(|| format!("{text}   {row:?}\n     expected {expected}, found {found}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

#[test]
fn what_stands_in_a_cell() {
    check(&[
        ("a", &[("a", "007")], "7"),
        ("a", &[("a", " 12 ")], "12"),
        ("a", &[("a", "-5.25")], "-5.25"),
        ("a", &[("a", "1e3")], "'1e3'"),
        ("a", &[("a", "inf")], "'inf'"),
        ("a", &[("a", "NaN")], "'NaN'"),
        ("a", &[("a", "infinity")], "'infinity'"),
        ("a", &[("a", "1,000")], "'1,000'"),
        ("a", &[("a", "１２")], "'１２'"),
        ("a", &[("a", "2026-02-30")], "'2026-02-30'"),
        ("a", &[("a", "2026-2-3")], "'2026-2-3'"),
        ("a", &[("a", "2026-12-10 14:30")], "2026-12-10 14:30"),
        ("a", &[("a", "2026-12-10 25:00")], "'2026-12-10 25:00'"),
        ("a", &[("a", "2026-12-10 is late")], "'2026-12-10 is late'"),
        ("a", &[("a", "[[Dec 10th, 2026]]")], "2026-12-10"),
        ("a", &[("a", "[[2026-12-10]]")], "2026-12-10"),
        ("a", &[("a", "Dec 10th, 2026")], "'Dec 10th, 2026'"),
        ("a", &[("a", "[[Garden]]")], "'[[Garden]]'"),
        ("a", &[("a", "[[Dec 10th, 2026]] [[Dec 11th, 2026]]")], "'[[Dec 10th, 2026]] [[Dec 11th, 2026]]'"),
        ("a", &[("a", "FALSE")], "false"),
        ("a", &[("a", "yes")], "'yes'"),
        ("a", &[], "nothing"),
        ("isEmpty(a)", &[("a", "")], "true"), // as a template leaves it
        ("a > 1", &[("a", "")], "false"),
        ("isEmpty(state)", &[], "true"),
        ("priority < 'B'", &[("priority", "A")], "true"),
        ("page", &[("page", "Garden")], "'Garden'"),
        ("page.year", &[("page", "2026-12-10")], "2026"), // a day's page: only marker and priority are text always
        ("page < 1990", &[("page", "1984")], "true"),
        // Untagged is an empty list, so that a filter by a tag stays on.
        ("tags.contains('garden')", &[], "false"),
        ("tags.length", &[], "0"),
        ("isEmpty(tags)", &[], "true"),
    ]);
}

#[test]
fn how_it_is_read() {
    check(&[
        ("cost-discount", &[("cost", "120"), ("discount", "20")], "nothing"),
        ("cost -discount", &[("cost", "120"), ("discount", "20")], "100"),
        ("cost -1", &[("cost", "120")], "119"),
        ("2-1", &[], "1"),
        ("10 - -3", &[], "13"),
        ("2 * -3", &[], "-6"),
        ("- 2 * 3", &[], "-6"),
        ("-2.abs()", &[], "-2"),
        ("1.5.round()", &[], "2"),
        ("!done == false", &[("done", "true")], "true"),
        ("8 / 4 / 2", &[], "1"),
        ("8 / 4 * 2", &[], "4"),
        ("1 + 2 % 2", &[], "1"),
        ("1 == 1 == true", &[], "true"),
        ("2 == 1 + 1 && 1 != 2", &[], "true"),
        ("_x + 1", &[("_x", "1")], "2"),
        ("2nd", &[("2nd", "1")], "error"),
        ("today", &[("today", "1")], "1"),
        ("if", &[("if", "1")], "1"),
        ("True", &[("true", "1")], "1"),
        ("\tcost\n+\u{a0}1", &[("cost", "1")], "2"),
        ("", &[], "error"),
        ("   ", &[], "error"),
        ("1 2", &[], "error"),
        ("1 +", &[], "error"),
        ("(1", &[], "error"),
        ("1)", &[], "error"),
        ("'abc", &[], "error"),
        ("a = 1", &[("a", "1")], "error"),
        ("a & b", &[], "error"),
        ("a | b", &[], "error"),
        ("a ? b : c", &[], "error"),
        ("'", &[], "error"),
        ("'\\", &[], "error"),
        ("é", &[], "nothing"),
        ("€", &[], "error"),
        (".", &[], "error"),
        ("if(true, 1)", &[], "error"),
        ("if(true, 1, 2, 3)", &[], "error"),
        ("IF(true, 1, 2)", &[], "error"),
        ("today(1)", &[], "error"),
        ("'a'.lower", &[], "error"),
        ("'a'.length()", &[], "error"),
        ("'a\\#b\\\\'", &[], "'a#b\\'"),
        ("\"it's\"", &[], "'it's'"),
        ("'a # b'", &[], "'a # b'"),
    ]);
}

#[test]
fn no_kind_becomes_another() {
    check(&[
        ("1 < 2 < 3", &[], "error"),
        ("cost + 1", &[], "error"),
        ("cost * 2", &[], "error"),
        ("null + null", &[], "error"),
        ("-null", &[], "error"),
        ("-'a'", &[], "error"),
        ("cost > 1", &[], "false"),
        ("cost <= 1", &[], "false"),
        ("cost >= cost", &[], "false"),
        ("!null", &[], "error"),
        ("null && true", &[], "error"),
        ("true && null", &[], "error"),
        ("false && null", &[], "false"),
        ("true && 1", &[], "error"),
        ("false || 1", &[], "error"),
        ("0 || true", &[], "error"),
        ("if(1, 2, 3)", &[], "error"),
        ("if(null, 2, 3)", &[], "error"),
        ("true + true", &[], "error"),
        ("a == '1'", &[("a", "1")], "false"),
        ("a == 'true'", &[("a", "true")], "false"),
        ("'a' == 'A'", &[], "false"),
        ("tags == tags", &[("tags", "a, b")], "true"),
        ("tags < tags", &[("tags", "a, b")], "error"),
        ("tags + 'x'", &[("tags", "a")], "error"),
        ("tags == 'a'", &[("tags", "a")], "false"),
        ("today() < 1", &[], "error"),
        ("today() - today()", &[], "error"),
        ("today() + 1", &[], "error"),
        ("today() == '2026-12-10'", &[], "false"),
        ("'a'.year", &[], "error"),
        ("today().length", &[], "error"),
        ("(1).length", &[], "error"),
        ("null.length", &[], "nothing"),
        ("'a'.round()", &[], "error"),
        ("'1'.contains(1)", &[], "error"),
        ("'a'.replace('a', 1)", &[], "error"),
        ("tags.join(1)", &[("tags", "a")], "error"),
        ("tags.contains(1)", &[("tags", "a")], "false"),
        ("isEmpty(1 / 0)", &[], "error"),
        ("isEmpty(false)", &[], "false"),
        ("isEmpty(' ')", &[], "false"),
        ("formula.nosuch", &[], "error"),
    ]);
}

#[test]
fn fixed_rounds_decimal_halves_away_from_zero() {
    check(&[
        ("(2.675).toFixed(2)", &[], "'2.68'"),
        ("(1.005).toFixed(2)", &[], "'1.01'"),
        ("(1.45).toFixed(1)", &[], "'1.5'"),
        ("(0 - 9.995).toFixed(2)", &[], "'-10.00'"),
        ("(1.00499).toFixed(2)", &[], "'1.00'"),
        ("(0.1).toFixed(20)", &[], "'0.10000000000000000000'"),
        ("(99.5).toFixed(0)", &[], "'100'"),
    ]);
}

#[test]
fn remainder_has_the_same_precision_as_division() {
    check(&[("0.3 % 0.1", &[], "0.1")]);
}

#[test]
fn numbers() {
    check(&[
        ("a % 1", &[("a", "1.5")], "0.5"),
        ("a + b", &[("a", ".5"), ("b", "+3")], "3.5"),
        ("a == '4 h'", &[("a", "4 h")], "true"), // a sum counts it as 4, a formula converts nothing
        ("0 / 0", &[], "error"),
        ("1 % 0", &[], "error"),
        ("(2.5).round()", &[], "3"),
        ("(3.5).round()", &[], "4"),
        ("(0.4 - 1).round()", &[], "-1"),
        ("(0 - 0.4).round()", &[], "0"), // not -0
        ("0 * -1", &[], "0"),
        ("-0", &[], "0"),
        ("(0 - 0.5).ceil()", &[], "0"),
        ("(2.5).toFixed(0)", &[], "'3'"), // as `round` says
        ("(0.125).toFixed(2)", &[], "'0.13'"),
        ("(0.5).toFixed(0)", &[], "'1'"),
        ("(0 - 0.001).toFixed(2)", &[], "'0.00'"),
        ("(1).toFixed(100).length", &[], "102"),
        ("(1).toFixed(101)", &[], "error"),
        ("(1).toFixed(0 - 1)", &[], "error"),
        ("(1).toFixed('1')", &[], "error"),
        (
            "a * a * a * a",
            &[("a", "1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000")],
            "error",
        ),
    ]);
}

#[test]
fn texts() {
    check(&[
        ("'ČESKÝ'.lower()", &[], "'český'"),
        ("'čaj'.length", &[], "3"),
        ("'Abc'.contains('abc')", &[], "false"),
        ("'Abc'.contains('')", &[], "true"),
        ("'aaa'.replace('', 'x')", &[], "'xaaa'"),
        ("'a.c'.replace('.', '$&')", &[], "'a$&c'"),
        ("' a '.trim().length", &[], "1"),
        ("'10' < '9'", &[], "true"),
        ("'a' < 'B'", &[], "true"), // as a dictionary has it, not by the signs' numbers
    ]);
}

#[test]
fn dates_and_spans() {
    check(&[
        ("d + '1M'", &[("d", "2026-03-31")], "2026-04-30"),
        ("d - '1M'", &[("d", "2026-03-31")], "2026-02-28"),
        ("d - '12M'", &[("d", "2026-01-15")], "2025-01-15"),
        ("d + '1w'", &[("d", "2026-12-28")], "2027-01-04"),
        ("d + '24h'", &[("d", "2026-12-31")], "2027-01-01 00:00"),
        ("d + '90m'", &[("d", "2026-12-31 23:00")], "2027-01-01 00:30"),
        ("d - '1s'", &[("d", "2026-01-01 00:00")], "2025-12-31 23:59"),
        ("d + '1M'", &[("d", "2026-01-31 08:15")], "2026-02-28 08:15"),
        ("d + '7D'", &[("d", "2026-12-28")], "error"),
        ("d + '1.5d'", &[("d", "2026-12-28")], "error"),
        ("d + '7'", &[("d", "2026-12-28")], "error"),
        ("d + 'd'", &[("d", "2026-12-28")], "error"),
        ("d + ''", &[("d", "2026-12-28")], "error"),
        ("d + 'é'", &[("d", "2026-12-28")], "error"),
        ("d + '99999999999999999999999d'", &[("d", "2026-12-28")], "error"),
        ("d + '9223372036854775807y'", &[("d", "2026-12-28")], "error"),
        ("d + '9223372036854775807w'", &[("d", "2026-12-28")], "error"),
        ("d - '9223372036854775807M'", &[("d", "2026-12-28")], "error"),
        ("d - '3000y'", &[("d", "2026-12-28")], "error"),
        ("d + '9000y'", &[("d", "2026-12-28")], "error"),
        ("d + '1d' > d", &[("d", "2026-12-28")], "true"),
        ("now() > today()", &[], "true"),
        ("now() < today() + '1d'", &[], "true"),
        ("now().format('HH:mm')", &[], "'14:30'"),
        ("d.format('D. M. čtvrtek mm MM')", &[("d", "2026-02-03 04:05")], "'D. M. čtvrtek 05 02'"),
        ("d.format('HH:mm')", &[("d", "2026-02-03")], "'00:00'"),
        ("d.relative()", &[("d", "2026-12-11")], "'in 1d'"),
        ("d.relative()", &[("d", "2026-12-09 23:59")], "'1d ago'"),
        ("d.relative()", &[("d", "2026-12-10 23:59")], "'today'"),
        ("d.relative()", &[("d", "2027-12-10")], "'in 365d'"),
        ("d.relative(1)", &[("d", "2027-12-10")], "error"),
        ("d.day + d.month", &[("d", "2026-12-28")], "40"),
    ]);
}

#[test]
fn formulas_that_use_others() {
    let said = |text: &str, formulas: &[(&str, &str)]| worked_out(text, &[("cost", "2")], formulas);
    assert_eq!(said("formula.My-Total + 1", &[("my_total", "cost * 2")]), "5");
    assert_eq!(said("true || formula.a", &[("a", "formula.a")]), "true");
    assert_eq!(said("formula.a", &[("a", "if(cost > 1, 1, formula.b)"), ("b", "formula.a")]), "1");
    assert_eq!(said("formula.a", &[("a", "if(cost > 1, formula.b, 1)"), ("b", "formula.a")]), "error");
    assert_eq!(said("formula.a + formula.a", &[("a", "cost + 1")]), "6");
    assert_eq!(said("isEmpty(formula.a)", &[("a", "1 +")]), "error");
    assert_eq!(said("formula.cost", &[]), "error");
}

/// Each as deep as may be, each leading to the next at its deepest place; on half the stack a thread has.
#[test]
fn a_chain_of_deep_formulas_does_not_blow_the_stack() {
    for (open, close) in [("(", ")"), ("-(", ")"), ("!", ""), ("if(true, ", ", 1)"), ("1 + (", ")"), ("isEmpty(", ")")]
    {
        for depth in [1, 50, 120, 240, 490, 100_000] {
            let deep = |n| format!("{}formula.f{n}{}", open.repeat(depth), close.repeat(depth));
            let chain: Vec<_> = (0..64).map(|n| (format!("f{n}"), deep(n + 1))).collect();
            let chain: Vec<_> = chain.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            std::thread::scope(|threads| {
                let small = std::thread::Builder::new().stack_size(1 << 20);
                let run = small.spawn_scoped(threads, || worked_out("formula.f0", &[], &chain));
                assert_eq!(run.unwrap().join().unwrap(), "error"); // there is no f64
            });
        }
    }
}

/// Each formula doubles the text of the one before.
#[test]
fn a_text_that_doubles_does_not_fill_the_memory() {
    let mut chain = vec![("f0".to_string(), format!("'{}'", "x".repeat(10_000)))];
    chain.extend((1..12).map(|n| (format!("f{n}"), format!("formula.f{0} + formula.f{0}", n - 1))));
    let chain: Vec<_> = chain.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(worked_out("formula.f3.length", &[], &chain), "80000");
    assert_eq!(worked_out("formula.f11", &[], &chain), "error");
}

#[test]
fn filters() {
    let kept = |text: &str, rows: &[Row]| {
        let view = View { now: now(), formulas: &HashMap::new() };
        let filter = formula::read(text).unwrap();
        kept(rows.len(), |n| value(&filter, &view, &|name| Some(cell(rows[n], name))).ok())
    };
    let rows: &[Row] = &[&[("cost", "5"), ("tags", "garden")], &[], &[("cost", "about 7")]];
    assert_eq!(kept("tags.contains('garden')", rows), Some(vec![0]));
    assert_eq!(kept("isEmpty(cost)", rows), Some(vec![1]));
    assert_eq!(kept("cost > 1", rows), None);
    assert_eq!(kept("cost > 1", &rows[..2]), Some(vec![0]));
    assert_eq!(kept("null", rows), None);
}

#[test]
fn totals() {
    let said = |function: &str, cells: &[&str]| {
        let cells: Vec<_> = cells.iter().map(|text| in_cell(text, DAY_TITLE)).collect();
        let (total, left_out) = total(Total::named(function).unwrap(), &cells);
        format!("{} without {left_out}", said(&total))
    };
    for (function, cells, expected) in [
        ("sum", &["-3", "3.5h", " 2 "][..], "2.5 without 0"),
        ("sum", &["$5", "about 7", "1"], "1 without 2"),
        ("sum", &["2026-12-01", "4"], "4 without 1"), // a date is no number
        ("sum", &["inf", "NaN", "1"], "1 without 2"),
        ("sum", &["", ""], "nothing without 0"),
        // Counted by their first digits these would make a wrong sum that looks right.
        ("sum", &["1,000", "1 200", "12. 10.", "5-7", "10 %", "3 (of 5)", "3,5", "5/10"], "13 without 6"),
        ("average", &[""], "nothing without 0"),
        ("average", &["1", "2", "x"], "1.5 without 1"),
        ("avg", &["1", "2"], "1.5 without 0"),
        ("median", &["10", "2", "9"], "9 without 0"),
        ("median", &["10", "2", "9", "1"], "5.5 without 0"),
        ("min", &["10", "2", "-1"], "-1 without 0"),
        ("max", &["10", "9"], "10 without 0"),
        ("range", &["-5", "5"], "10 without 0"),
        ("stddev", &["2", "4", "4", "4", "5", "5", "7", "9"], "2 without 0"),
        ("earliest", &["[[Dec 10th, 2026]]", "2026-12-10 08:00", "2026-12-11", "soon"], "2026-12-10 without 1"),
        ("latest", &["2026-12-10 08:00", "2026-12-10 09:00", "5"], "2026-12-10 09:00 without 1"),
        ("empty", &["", " ", "x"], "2 without 0"),
        ("filled", &["", " ", "x"], "1 without 0"),
        ("count", &["", " ", "x"], "1 without 0"),
        ("unique", &["a", "a ", "b", ""], "2 without 0"),
        ("unique", &["2", "2.0", "a", "A"], "3 without 0"),
        ("checked", &["[X]", " TRUE", "x", "", "0"], "3 without 0"),
        ("unchecked", &["[X]", "TRUE", "", "0", "[ ]"], "3 without 0"),
        ("count", &[], "0 without 0"),
    ] {
        assert_eq!(said(function, cells), expected, "{function} {cells:?}");
    }
    assert!(Total::named("nosuch").is_none());
}
