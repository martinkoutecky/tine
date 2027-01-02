use conformance::abilities::{Formula, Row};
use conformance::fixtures::Get;
use facts::formula::{in_cell, value, Value, View};
use page::{formula, PropertyName, Settings, Total};
use std::collections::{BTreeMap, HashMap};

fn result(v: Value) -> Formula {
    match v {
        Value::Text(s) => Formula::Text(s),
        Value::Number(n) => Formula::Number(n),
        Value::Bool(b) => Formula::Bool(b),
        Value::Date { at, has_time: false } => Formula::Date(at.day.as_said("yyyy-MM-dd")),
        Value::Nothing => Formula::Nothing,
        other => panic!("no such result type in the examples: {other:?}"),
    }
}

fn cells(row: &Row) -> HashMap<PropertyName, Value> {
    let title = Settings::default().day_title;
    [row, &row["properties"]]
        .into_iter()
        .flat_map(|obj| obj.as_object().into_iter().flatten())
        .filter(|(k, _)| *k != "properties")
        .map(|(key, v)| {
            let value = match key.as_str() {
                "tags" => Value::List(v.strings()),
                "state" | "priority" | "page" => Value::Text(v.as_str().unwrap().into()),
                _ => in_cell(v.as_str().unwrap(), &title),
            };
            (PropertyName::of(key), value)
        })
        .collect()
}

pub(super) fn evaluate(text: &str, named: &BTreeMap<String, String>, row: &Row, today: &str) -> Formula {
    let formulas = named.iter().map(|(k, v)| (PropertyName::of(k), formula::read(v))).collect();
    let now = page::date_in(today, "").unwrap().0;
    let row = cells(row);
    let Ok(expr) = formula::read(text) else { return Formula::Error };
    value(&expr, &View { now, formulas: &formulas }, &|key| Some(row.get(key).cloned().unwrap_or(Value::Nothing)))
        .map_or(Formula::Error, result)
}

pub(super) fn filter(text: &str, rows: &[Row]) -> Vec<usize> {
    let rows: Vec<_> = rows.iter().map(cells).collect();
    let view = View { now: crate::small::clock().now, formulas: &HashMap::new() };
    let filter = formula::read(text).unwrap();
    let says = |row: &HashMap<_, _>| match value(&filter, &view, &|key| row.get(key).cloned()) {
        Ok(Value::Bool(yes)) => Some(yes),
        _ => None,
    };
    // A filter that fails is off (09).
    let all: Option<Vec<bool>> = rows.iter().map(says).collect();
    (0..rows.len()).filter(|&n| all.as_ref().is_none_or(|all| all[n])).collect()
}

pub(super) fn total(function: &str, cells: &[String]) -> Formula {
    let title = Settings::default().day_title;
    let values: Vec<_> = cells.iter().map(|s| in_cell(s, &title)).collect();
    result(facts::totals::total(Total::named(function).unwrap(), &values).0)
}
