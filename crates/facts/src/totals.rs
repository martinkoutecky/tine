//! What stands under a column (chapter 09).
use crate::formula::Value;
use page::{Total, number_before};
use std::collections::HashSet;

/// Of all cells of a column, and how many were left out because they can't be counted. `Nothing`: there was none to count.
pub fn total(how: Total, cells: &[Value]) -> (Value, usize) {
    let count = |fits: fn(&Value) -> bool| (Value::Number(cells.iter().filter(|c| fits(c)).count() as f64), 0);
    match how {
        Total::Empty => count(is_empty),
        Total::Filled => count(|c| !is_empty(c)),
        Total::Checked => count(is_ticked),
        Total::Unchecked => count(|c| !is_ticked(c)),
        Total::Unique => {
            let different: HashSet<_> = cells.iter().filter(|c| !is_empty(c)).map(|c| format!("{c:?}")).collect();
            (Value::Number(different.len() as f64), 0)
        }
        Total::Earliest | Total::Latest => {
            let mut dates: Vec<_> = cells.iter().filter(|c| matches!(c, Value::Date { .. })).collect();
            dates.sort_by_key(|c| if let Value::Date { at, .. } = c { Some(*at) } else { None });
            let found = if how == Total::Earliest { dates.first() } else { dates.last() };
            (found.map_or(Value::Nothing, |d| (*d).clone()), left_out(cells, dates.len()))
        }
        _ => {
            let mut numbers: Vec<f64> = cells.iter().filter_map(number_in).collect();
            numbers.sort_by(f64::total_cmp);
            let total = of_numbers(how, &numbers).map(crate::formula::rounded).filter(|n| n.is_finite());
            (total.map_or(Value::Nothing, |n| Value::Number(n + 0.0)), left_out(cells, numbers.len()))
        }
    }
}

fn of_numbers(how: Total, sorted: &[f64]) -> Option<f64> {
    let (min, max) = (sorted.first()?, sorted.last()?);
    let average = |numbers: &mut dyn Iterator<Item = f64>| numbers.sum::<f64>() / sorted.len() as f64;
    let mean = average(&mut sorted.iter().copied());
    let half = sorted.len() / 2;
    Some(match how {
        Total::Sum => sorted.iter().sum(),
        Total::Average => mean,
        Total::Median if sorted.len().is_multiple_of(2) => (sorted[half - 1] + sorted[half]) / 2.0,
        Total::Median => sorted[half],
        Total::Min => *min,
        Total::Max => *max,
        Total::Range => max - min,
        Total::Stddev => average(&mut sorted.iter().map(|n| (n - mean).powi(2))).sqrt(),
        _ => return None,
    })
}

fn left_out(cells: &[Value], counted: usize) -> usize {
    cells.iter().filter(|c| !is_empty(c)).count() - counted
}

fn is_empty(cell: &Value) -> bool {
    match cell {
        Value::Nothing => true,
        Value::Text(text) => text.trim().is_empty(),
        Value::List(all) => all.is_empty(),
        _ => false,
    }
}

fn is_ticked(cell: &Value) -> bool {
    match cell {
        Value::Bool(yes) => *yes,
        Value::Text(text) => {
            ["done", "true", "yes", "checked", "x", "[x]"].contains(&text.trim().to_lowercase().as_str())
        }
        _ => false,
    }
}

/// `4 h` is 4; what is none is left out, which is said.
fn number_in(cell: &Value) -> Option<f64> {
    match cell {
        Value::Number(n) => Some(*n),
        Value::Text(text) => number_before(text).map(|(n, _)| n),
        _ => None,
    }
}
