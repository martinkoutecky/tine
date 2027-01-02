//! `formulas/`.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{ask, connected, Calc, Formula, Subject};
use crate::fixtures::{self, Get};
use crate::report::{same, Report};

fn value(v: &Value) -> Formula {
    let (kind, v) = v.as_object().and_then(|o| o.iter().next()).expect("a result");
    match kind.as_str() {
        "number" => Formula::Number(v.as_f64().unwrap()),
        "text" => Formula::Text(v.as_str().unwrap().into()),
        "bool" => Formula::Bool(v.as_bool().unwrap()),
        "date" => Formula::Date(v.as_str().unwrap().into()),
        "nothing" => Formula::Nothing,
        "error" => Formula::Error,
        other => panic!("unknown result kind {other}"),
    }
}

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    let expressions = fixtures::json("formulas/expressions.json");
    let today = expressions.s("today");
    for (i, case) in expressions.a("cases").iter().enumerate() {
        let formula = case.s("formula");
        let named: BTreeMap<String, String> = case["formulas"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().into()))
            .collect();
        let short: String = formula.chars().take(40).collect();
        ask(report, format!("formulas/expression/{}-{short}", i + 1), "formula", value(&case["result"]), || {
            s.formula(formula, &named, &case["row"], today)
        });
    }
    for row in fixtures::json("formulas/stored-lines.json").as_array().unwrap() {
        let expression = row.s("expression");
        let wanted = (row.s("stored").to_string(), expression.to_string());
        ask(report, format!("formulas/stored/{expression}"), "stored_formula", wanted, || s.stored_formula(expression));
    }
    let filters = fixtures::json("formulas/filters.json");
    let rows = filters.a("rows");
    for case in filters.a("cases") {
        let filter = case.s("filter");
        report.case(format!("formulas/filter/{filter}"), || {
            let kept = connected(s.filter(filter, rows), "filter")?;
            let kept: Vec<String> =
                kept.iter().map(|&i| rows.get(i).map_or("?".into(), |r| r.s("item").to_string())).collect();
            same("rows that stay", case["kept"].strings(), kept)
        });
    }
    for case in fixtures::json("formulas/column-totals.json").as_array().unwrap() {
        let function = case.s("function");
        let cells = case["values"].strings();
        let wanted = match &case["result"] {
            Value::String(d) => Formula::Date(d.clone()),
            v => Formula::Number(v.as_f64().unwrap()),
        };
        ask(report, format!("formulas/total/{function}"), "column_total", wanted, || s.column_total(function, &cells));
    }
    for (i, case) in fixtures::json("formulas/calculator.json").as_array().unwrap().iter().enumerate() {
        let lines = case["lines"].strings();
        let wanted: Vec<Option<Calc>> = case
            .a("results")
            .iter()
            .map(|r| match r {
                Value::Null => None,
                Value::String(v) => Some(Calc::Value(v.clone())),
                v => {
                    assert_eq!(v["error"], true);
                    Some(Calc::Error)
                }
            })
            .collect();
        ask(report, format!("formulas/calculator/{}-{}", i + 1, lines.join("; ")), "calculate", wanted, || {
            s.calculate(&lines)
        });
    }
}
