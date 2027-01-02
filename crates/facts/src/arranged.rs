//! The results of a query in the order, the groups and with the totals that were asked for (chapter 08, "What the answer looks
//! like").
use crate::answer::{Arranged, Cell, Group, Piece, Totalled};
use crate::compared::Weight;
use crate::fields::{Of, as_words, link};
use crate::formula::{Value, Worked};
use crate::totals::total;
use page::{Field, PropertyName, Settings, Snapshot, SortBy, TotalOf, View};
use queries::{OrderBy, Query};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

/// What of a result is needed for that: found out as it is found, so that only a page that differs is read again.
#[derive(Clone, Debug, Default)]
pub(crate) struct Row {
    /// What its formulas and the filter read, as `Plan` has asked for it.
    pub(crate) inputs: Vec<Value>,
    /// What its formulas give, once all rows are known (`Plan::evaluate`).
    pub(crate) results: HashMap<PropertyName, Worked>,
    pub(crate) keys: Vec<Option<Weight>>,
    /// Under what it stands; nothing: it has none, or nobody groups.
    pub(crate) groups: Vec<(Weight, Cell)>,
    pub(crate) values: Vec<Value>,
    /// Those in which it has something, if the table is to show all.
    pub(crate) fields: Vec<Field>,
}

impl Row {
    pub(crate) fn of(query: &Query, plan: &crate::computed::Plan, mut of: Of) -> Self {
        let shown = &query.shown;
        let values =
            shown.totals.iter().filter_map(|total| if let TotalOf::Field(f, _) = total { Some(f) } else { None });
        Row {
            inputs: plan.inputs(&mut of),
            results: HashMap::new(),
            keys: query.order.iter().map(|by| of.sort_weight(by)).collect(),
            groups: shown.group.iter().flat_map(|field| of.groups(field)).collect(),
            values: values.map(|field| of.value(field)).collect(),
            fields: if matches!(shown.view, View::Table | View::Board) || !shown.expressions.is_empty() {
                of.fields()
            } else {
                vec![]
            },
        }
    }
}

/// A group as it is gathered.
struct InGroup {
    key: String,
    /// The row that stands first among all.
    first: usize,
    weight: Weight,
    of: Cell,
    rows: Vec<usize>,
}

/// Do the results stand in the order of the pages, all of them and with nothing to be known of all?
pub(crate) fn is_plain(query: &Query) -> bool {
    let shown = &query.shown;
    shown.expressions.is_empty()
        && query.order.is_empty()
        && query.sample.is_none()
        && shown.group.is_none()
        && shown.totals.is_empty()
        && !matches!(shown.view, View::Table | View::Board)
}

/// `found`: what the rows have, also those that the filter or the sample leaves out, so that no column goes with them.
/// `rows`: in the order of the pages, after the sample. Which of them are shown, one after the other: a result with several
/// values stands in several groups. `matches`: so many fit before the sample. `most` are shown, and of the others those that stay.
pub(crate) fn arranged(
    query: &Query,
    found: &BTreeSet<&Field>,
    rows: &[&Row],
    matches: usize,
    (most, stays): (usize, &dyn Fn(usize) -> bool),
    graph: &Snapshot,
) -> (Vec<usize>, Arranged) {
    let settings = &graph.settings;
    let shown = &query.shown;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|a, b| compare(&query.order, &rows[*a].keys, &rows[*b].keys));
    let totals = |these: &[usize]| totals(&shown.totals, rows, these, settings);
    let mut arranged = Arranged {
        filter_off: None,
        unfiltered: None,
        available: vec![],
        view: shown.view,
        ways: shown.ways,
        by_page: shown.by_page,
        order: query
            .order
            .iter()
            .filter_map(|by| Some(SortBy { field: by.what.field()?, descending: !by.ascending }))
            .collect(),
        group: shown.group.clone(),
        largest_first: shown.largest_first,
        sample: query.sample,
        results: rows.len(),
        matches,
        plain: shown.plain.clone(),
        columns: vec![],
        chosen: shown.columns.clone(),
        totals: totals(&order),
        groups: vec![],
        cells: vec![],
        written: vec![],
        ticked: vec![],
        heads: vec![],
    };
    if shown.view == View::Table {
        arranged.columns = columns(query, found);
    }
    let cut = |these: &[usize], most: usize| -> Vec<usize> {
        let (first, rest) = these.split_at(most.min(these.len()));
        first.iter().chain(rest.iter().filter(|row| stays(**row))).copied().collect()
    };
    let Some(field) = &shown.group else {
        return (cut(&order, most), arranged);
    };
    let mut all: Vec<InGroup> = Vec::new();
    let mut by_weight: HashMap<String, usize> = HashMap::new();
    let mut without = Vec::new();
    // one page by any of its names
    let mut called: HashMap<&str, (Weight, Cell)> = HashMap::new();
    let own = |name: &str| {
        let page = if let page::Answer::Is(page) = graph.directory.page_named(name) { page } else { None };
        let name = page.and_then(|page| graph.directory.name_of(page)).unwrap_or(name);
        (Weight::of_name(name, settings), link(name.to_owned()))
    };
    for &row in &order {
        if rows[row].groups.is_empty() {
            without.push(row);
        }
        for (weight, cell) in &rows[row].groups {
            let (weight, cell) = match &cell[..] {
                [Piece { page: Some(name), .. }] => &*called.entry(name).or_insert_with(|| own(name)),
                _ => &(weight.clone(), cell.clone()),
            };
            let key = format!("{weight:?}");
            let at = *by_weight.entry(key.clone()).or_insert_with(|| {
                all.push(InGroup { key, first: row, weight: weight.clone(), of: cell.clone(), rows: vec![] });
                all.len() - 1
            });
            let group = &mut all[at];
            if group.rows.last() != Some(&row) {
                group.rows.push(row);
            }
            group.first = row.min(group.first);
        }
    }
    let is_sorted_by_it = query.order.first().is_some_and(|by| by.what.field().as_ref() == Some(field));
    match field {
        _ if is_sorted_by_it => {}
        Field::Page => all.sort_by_key(|group| group.first), // pages in their own order: the newest day first
        _ => all.sort_by(|a, b| a.weight.order(&b.weight)),
    }
    if shown.largest_first {
        all.sort_by_key(|group| std::cmp::Reverse(group.rows.len())); // those of one size stay as they stood
    }
    let groups = all.into_iter().map(|group| (group.key, group.of, group.rows));
    let groups = groups.chain((!without.is_empty()).then_some((String::new(), vec![], without)));
    let mut shown_rows = Vec::new();
    for (key, of, these) in groups {
        let its = cut(&these, most.saturating_sub(shown_rows.len()));
        let shown = its.len();
        shown_rows.extend(its);
        // those of which nothing is shown yet are counted all the same
        arranged.groups.push(Group { key, of, results: these.len(), shown, totals: totals(&these) });
    }
    (shown_rows, arranged)
}

fn columns(query: &Query, found: &BTreeSet<&Field>) -> Vec<Field> {
    let is_page = |field: &Field| !query.of_blocks && matches!(field, Field::Title | Field::Page);
    let first = if query.of_blocks { Field::Title } else { Field::Page };
    match &query.shown.columns {
        Some(chosen) => {
            let mut columns: Vec<Field> = Vec::new();
            for field in chosen {
                let field = if is_page(field) { Field::Page } else { field.clone() };
                if !columns.contains(&field) {
                    columns.push(field);
                }
            }
            if columns.is_empty() { vec![first] } else { columns }
        }
        None => {
            // the page behind what every block can have, the properties by their names
            let found = found.iter().copied().filter(|f| !matches!(f, Field::Title | Field::Page | Field::Formula(_)));
            let (properties, own): (Vec<_>, Vec<_>) = found.partition(|f| matches!(f, Field::Property(_)));
            let page = (query.of_blocks && !query.is_under()).then_some(Field::Page);
            let all = std::iter::once(first).chain(own.into_iter().cloned()).chain(page);
            let formulas = query.shown.expressions.iter().filter_map(|e| e.name.clone().map(Field::Formula));
            let all = all.chain(properties.into_iter().cloned()).chain(formulas);
            let said = &query.shown.fields;
            let (title, others): (Vec<_>, Vec<_>) = all.partition(|f| *f == Field::Title && !said.contains(f));
            let mut columns: Vec<Field> = Vec::new();
            for field in title.into_iter().chain(said.iter().cloned()).chain(others) {
                if !columns.contains(&field) {
                    columns.push(field);
                }
            }
            columns
        }
    }
}

fn totals(wanted: &[TotalOf], rows: &[&Row], these: &[usize], settings: &Settings) -> Vec<Totalled> {
    let mut column = 0;
    let one = |of: &TotalOf| {
        let (value, left_out) = match of {
            TotalOf::Count => (Value::Number(these.len() as f64), 0),
            TotalOf::Field(field, how) => {
                // what can't be worked out is neither empty nor anything else
                let is_wrong = |row: &Row| matches!(field, Field::Formula(name) if row.results[name].is_err());
                let rows = these.iter().map(|row| rows[*row]).filter(|row| !is_wrong(row));
                let cells: Vec<Value> = rows.map(|row| row.values[column].clone()).collect();
                column += 1;
                let (value, left) = total(*how, &cells);
                (value, left + (these.len() - cells.len()))
            }
        };
        Totalled { of: of.clone(), value: as_words(&value, settings), left_out }
    };
    wanted.iter().map(one).collect()
}

/// What has nothing to be sorted by comes last, whichever way.
fn compare(order: &[OrderBy], a: &[Option<Weight>], b: &[Option<Weight>]) -> Ordering {
    let by = |((by, a), b): ((&OrderBy, &Option<Weight>), &Option<Weight>)| match (a, b) {
        (Some(a), Some(b)) if by.ascending != matches!(by.fallback, Some(queries::Fallback::Priority(_))) => a.order(b),
        (Some(a), Some(b)) => a.order_down(b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    };
    order.iter().zip(a).zip(b).map(by).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
}
