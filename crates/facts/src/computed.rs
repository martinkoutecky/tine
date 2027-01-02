//! The computed columns and the filter of an answer (chapter 09). A page gives what the expressions read; they are worked out
//! when all rows are there, for only then is it known which columns there are and whether the filter holds for each.
use crate::arranged::Row;
use crate::compared::Weight;
use crate::fields::{LONGEST, Of, as_words, cut, words};
use crate::formula::{self, Value, Worked, Wrong};
use crate::{Cell, Piece};
use page::formula::{Expr, Mistake, read};
use page::{Expression, Field, Moment, PropertyName, Settings, TotalOf, View, name_key};
use queries::{Key, Query};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) type Run<'a> = (Moment, &'a AtomicBool);

/// Read once for a question.
#[derive(Default)]
pub(crate) struct Plan {
    formulas: HashMap<PropertyName, Result<Expr, Mistake>>,
    filter: Option<Result<Expr, Mistake>>,
    /// Those of which something is shown.
    wanted: HashSet<PropertyName>,
    /// What they all read, and the how-manieth of it each name is.
    inputs: Vec<Field>,
    places: HashMap<PropertyName, usize>,
}

impl Plan {
    pub(crate) fn new(query: &Query) -> Self {
        let mut plan = Self::default();
        let shown = &query.shown;
        for Expression { name, source } in &shown.expressions {
            let expression = read(source);
            if let Ok(expression) = &expression {
                plan.needs(expression);
            }
            match name {
                Some(name) => _ = plan.formulas.insert(name.clone(), expression),
                None => plan.filter = Some(expression),
            }
        }
        let totals = shown.totals.iter().filter_map(|t| if let TotalOf::Field(f, _) = t { Some(f) } else { None });
        let order = query.order.iter().filter_map(|by| by.what.field());
        let lists = [&shown.fields, shown.columns.as_ref().unwrap_or(&vec![])].map(Clone::clone).concat();
        let named = shown.group.iter().chain(totals).cloned().chain(order).chain(lists);
        plan.wanted = named.filter_map(|f| if let Field::Formula(name) = f { Some(name) } else { None }).collect();
        if shown.view == View::Table && shown.columns.is_none() {
            plan.wanted.extend(plan.formulas.keys().cloned());
        }
        plan
    }

    fn needs(&mut self, expr: &Expr) {
        match expr {
            Expr::Column(name) if !self.places.contains_key(name) => {
                self.places.insert(name.clone(), self.inputs.len());
                self.inputs.push(page::formula::field(name));
            }
            Expr::Two(a, _, b) => {
                self.needs(a);
                self.needs(b);
            }
            Expr::Minus(a) | Expr::Not(a) | Expr::Part(a, _) => self.needs(a),
            Expr::Call(_, args) => args.iter().for_each(|arg| self.needs(arg)),
            Expr::Method(of, _, args) => {
                self.needs(of);
                args.iter().for_each(|arg| self.needs(arg));
            }
            _ => {}
        }
    }

    pub(crate) fn inputs(&self, of: &mut Of) -> Vec<Value> {
        self.inputs
            .iter()
            .map(|f| match (f, of.value(f)) {
                (Field::Scheduled | Field::Deadline, Value::Date { at, .. }) => {
                    Value::Date { at: Moment { day: at.day, hour: 0, minute: 0, second: 0 }, has_time: false }
                }
                (_, v) => v,
            })
            .collect()
    }

    /// `seen`: columns that the last answer had. `stays`: this row, whatever the filter says, which isn't asked about it: what one is still writing there turns it off for no other. If `gone` comes true nobody waits for this any more, and nothing is kept.
    pub(crate) fn evaluate<'a>(
        &self,
        query: &'a Query,
        seen: &'a [Field],
        rows: &[&'a Row],
        stays: impl Fn(usize) -> bool,
        settings: &Settings,
        (now, gone): Run,
    ) -> Evaluated<'a> {
        let shown = &query.shown;
        let found: BTreeSet<&Field> = rows.iter().flat_map(|row| &row.fields).chain(seen).collect();
        let is_known = |field: &Field| {
            let is_said = || shown.declared.iter().chain(shown.columns.iter().flatten()).any(|f| f == field);
            !matches!(field, Field::Property(_)) || found.contains(field) || is_said()
        };
        let known: Vec<bool> = self.inputs.iter().map(is_known).collect();
        let view = formula::View { now, formulas: &self.formulas };
        let mut filter = self.filter.as_ref().map(|filter| filter.as_ref().map_err(|why| Wrong::Unread(why.clone())));
        let (mut kept, mut worked) = (Vec::new(), Vec::new());
        let has_work = !self.wanted.is_empty() || self.filter.is_some();
        for (at, row) in rows.iter().enumerate().take_while(|_| has_work) {
            if gone.load(Ordering::Relaxed) {
                return Evaluated { found, off: None, rows: vec![], kept: vec![] };
            }
            let cell = |name: &PropertyName| {
                let input = self.places[name];
                known[input].then(|| row.inputs[input].clone())
            };
            let mut formulas = formula::Row::new(&view, &cell);
            if stays(at) {
                kept.push(at);
            } else if let Some(Ok(by)) = filter {
                match formulas.keeps(by) {
                    Ok(fits) => kept.extend(fits.then_some(at)),
                    Err(why) => filter = Some(Err(why)),
                }
            }
            if !self.wanted.is_empty() {
                let results = self.wanted.iter().map(|name| (name.clone(), formulas.formula(name))).collect();
                worked.push(row.with(results, query, settings));
            }
        }
        let off = filter.and_then(Result::err);
        if self.filter.is_none() || off.is_some() {
            kept = (0..rows.len()).collect();
        }
        Evaluated { found, off, rows: worked, kept }
    }
}

pub(crate) struct Evaluated<'a> {
    /// The fields of all rows.
    pub(crate) found: BTreeSet<&'a Field>,
    /// Why the filter keeps all.
    pub(crate) off: Option<Wrong>,
    /// With what was worked out; none if nothing was asked for.
    pub(crate) rows: Vec<Row>,
    pub(crate) kept: Vec<usize>,
}

/// As `Weight` orders what stands in the file.
fn weight(value: &Worked) -> Option<Weight> {
    Some(match value.as_ref().ok()? {
        Value::Nothing => return None,
        Value::Number(n) => Weight::Number(*n),
        Value::Date { at, has_time } => Weight::Day(at.day, has_time.then_some((at.hour, at.minute))),
        Value::Bool(b) => Weight::Text(b.to_string()),
        Value::List(all) => Weight::Text(name_key(all.first()?)),
        Value::Text(t) => Weight::Text(name_key(t)),
    })
}

impl Row {
    /// With these results, where it is ordered, grouped and counted by them.
    fn with(&self, results: HashMap<PropertyName, Worked>, query: &Query, settings: &Settings) -> Row {
        let Row { keys, groups, values, .. } = self;
        let (keys, groups, values) = (keys.clone(), groups.clone(), values.clone());
        let mut row = Row { results, keys, groups, values, ..Row::default() };
        for (key, by) in row.keys.iter_mut().zip(&query.order) {
            if let Key::Formula(name) = &by.what {
                *key = weight(&row.results[name]);
            }
        }
        if let Some(Field::Formula(name)) = &query.shown.group {
            let result = &row.results[name];
            let weight = weight(result).or_else(|| result.as_ref().err().cloned().map(Weight::Error));
            row.groups = weight.map(|weight| (weight, row.computed(name, settings, LONGEST))).into_iter().collect();
        }
        let fields = query.shown.totals.iter().filter_map(|t| match t {
            TotalOf::Field(f, _) => Some(f),
            _ => None,
        });
        for (value, field) in row.values.iter_mut().zip(fields) {
            if let Field::Formula(name) = field {
                *value = row.results[name].clone().unwrap_or(Value::Nothing);
            }
        }
        row
    }

    /// As it is shown, never to be written.
    pub(crate) fn computed(&self, name: &PropertyName, settings: &Settings, longest: usize) -> Cell {
        match &self.results[name] {
            Ok(value) => words(cut(as_words(value, settings), longest)),
            Err(why) => vec![Piece { words: "⚠".into(), wrong: Some(why.clone()), covered: false, page: None }],
        }
    }
}
