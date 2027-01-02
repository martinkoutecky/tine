//! Which properties are used, and what stands in them (chapter 05).
use crate::Used;
use crate::compared::Weight;
use crate::heads::Heads;
use crate::lists::Turn;
use crate::names::begins_as_meant;
use crate::walk::{Stop, walk};
use page::{PropertyName, Settings, fit, fold, name_key, used_in};
use rules::{Page, PageId, Pages};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use ts_rs::TS;

/// The properties of a page's blocks, one after the other.
type OfPage = Vec<((PropertyName, String), Vec<String>)>;

/// Of the pages that have some. Follows by the pages that differ, like the other lists, but only when it is asked.
#[derive(Debug, Default)]
pub(crate) struct Properties {
    of: Pages,
    settings: Arc<Settings>,
    pub(crate) turn: Turn,
    pages: HashMap<PageId, OfPage>,
}

/// The pages that differ, and what stands on them now.
pub(crate) struct Read {
    touched: BTreeSet<PageId>,
    now: HashMap<PageId, OfPage>,
}

impl Properties {
    /// What stands on the pages that differ. `None`: stopped.
    pub(crate) fn read(&self, graph: &page::Snapshot, stop: &Stop, meanwhile: &mut dyn FnMut()) -> Option<Read> {
        let is_same = self.settings.properties == graph.settings.properties;
        let of = if is_same { &self.of } else { &Pages::default() };
        let gone = of.differing(&graph.pages);
        let touched: BTreeSet<PageId> = graph.pages.differing(of).into_iter().chain(gone).collect();
        let pages: Vec<&Arc<Page>> = touched.iter().filter_map(|p| graph.pages.get(*p)).collect();
        let on_page = |page: &Arc<Page>, found: &mut Vec<(PageId, OfPage)>| {
            let kind = page.kind();
            let used = page
                .row()
                .iter()
                .filter(|b| b.is_here())
                .flat_map(|b| used_in(b, kind, &graph.settings.properties))
                .collect();
            found.push((page.id, used));
        };
        let mut now = HashMap::new();
        let take = |found: Vec<(PageId, OfPage)>| {
            now.extend(found.into_iter().filter(|(_, used)| !used.is_empty()));
            meanwhile();
        };
        (pages.is_empty() || walk(&pages, stop, on_page, take)).then_some(Read { touched, now })
    }

    pub(crate) fn follow(&mut self, graph: &page::Snapshot, Read { touched, mut now }: Read) {
        if self.settings.properties != graph.settings.properties {
            *self = Properties { settings: graph.settings.clone(), ..Properties::default() };
        }
        for page in &touched {
            let used = now.remove(page);
            if self.pages.get(page) != used.as_ref() {
                self.turn.turns();
            }
            self.pages.remove(page);
            self.pages.extend(used.map(|used| (*page, used)));
        }
        self.of = graph.pages.clone();
    }

    /// A name for each block that has it.
    pub(crate) fn names(&self) -> BTreeMap<String, Vec<&str>> {
        let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for ((name, spelled), _) in self.pages.values().flatten() {
            found.entry(name.as_page().to_owned()).or_default().push(spelled);
        }
        found
    }

    /// The same for the things in the values of this one.
    pub(crate) fn values(&self, of: &str) -> BTreeMap<String, Vec<&str>> {
        let of = PropertyName::of(of);
        let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for thing in self.pages.values().flatten().filter(|((name, _), _)| *name == of).flat_map(|(_, t)| t) {
            found.entry(name_key(thing)).or_default().push(thing);
        }
        found
    }
}

/// Those that fit best first, then the most used, then by name.
pub(crate) fn fitting(all: BTreeMap<String, Vec<&str>>, typed: &str, accents_count: bool) -> Vec<Used> {
    let meant = typed;
    let typed = fold(typed.trim(), accents_count);
    let ranked = |(key, said): (String, Vec<&str>)| {
        let fit = fit(&fold(&key, accents_count), &typed)?;
        let words = most_used(&said).to_owned();
        let begins = begins_as_meant(&words, meant);
        Some(((fit, Reverse(said.len()), key), Used { words, blocks: said.len(), begins }))
    };
    let mut all: Vec<_> = all.into_iter().filter_map(ranked).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all.into_iter().map(|(_, used)| used).collect()
}

/// Of equal ones the first.
fn most_used<'a>(said: &[&'a str]) -> &'a str {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    said.iter().for_each(|s| *counts.entry(s).or_default() += 1);
    counts.into_iter().max_by_key(|(name, n)| (*n, Reverse(*name))).map_or("", |(name, _)| name)
}

/// A property, and what stands in it (chapter 05).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PropertyKind {
    pub name: PropertyName,
    pub kind: ValueKind,
    /// Its page says so with `tine.type::`; else it is what most of its values are.
    pub declared: bool,
    pub many: bool,
    /// So many of its values are of another kind.
    pub wrong: usize,
    pub choices: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum ValueKind {
    /// Nothing stands in it yet.
    Unknown,
    Text,
    Number,
    Date,
    Datetime,
    Checkbox,
    Ref,
    Choice,
}

impl ValueKind {
    fn of(value: &str, settings: &Settings) -> Self {
        match Weight::of(value, settings) {
            _ if matches!(value, "true" | "false") => ValueKind::Checkbox,
            Weight::Number(_) => ValueKind::Number,
            Weight::Day(_, Some(_)) => ValueKind::Datetime,
            Weight::Day(_, None) => ValueKind::Date,
            Weight::Text(_) if queries::is_reference(value) => ValueKind::Ref,
            Weight::Error(_) => ValueKind::Unknown,
            Weight::Text(_) | Weight::Size(..) => ValueKind::Text,
        }
    }
}

/// `list of enum:a,b`: the kind, whether there are several, and the choices.
fn declared(said: &str) -> (ValueKind, bool, Vec<String>) {
    let one = said.strip_prefix("list of ");
    let (kind, choices) = match one.unwrap_or(said) {
        "number" => (ValueKind::Number, ""),
        "date" => (ValueKind::Date, ""),
        "datetime" => (ValueKind::Datetime, ""),
        "checkbox" => (ValueKind::Checkbox, ""),
        "ref" => (ValueKind::Ref, ""),
        word => word.strip_prefix("enum:").map_or((ValueKind::Text, ""), |choices| (ValueKind::Choice, choices)),
    };
    let choices = choices.split(',').map(str::trim).filter(|one| !one.is_empty()).map(str::to_owned).collect();
    (kind, one.is_some() || said == "list", choices)
}

impl Properties {
    /// The most used first.
    pub(crate) fn kinds(&self, graph: &page::Snapshot, heads: &Heads) -> Vec<PropertyKind> {
        let mut all: BTreeMap<&str, (&PropertyName, Vec<&Vec<String>>)> = BTreeMap::new();
        for ((name, _), values) in self.pages.values().flatten() {
            all.entry(name.as_page()).or_insert((name, vec![])).1.push(values);
        }
        let mut all: Vec<_> = all.into_values().collect();
        all.sort_by_key(|(_, blocks)| Reverse(blocks.len()));
        let own = PropertyName::of("tine.type");
        let one = |(name, blocks): (&PropertyName, Vec<&Vec<String>>)| {
            let page = graph.directory.whose_own(name.as_page());
            let said = page.and_then(|page| heads.of(page).iter().find(|said| said.name == own));
            let mut counts: BTreeMap<ValueKind, usize> = BTreeMap::new();
            let values = || blocks.iter().copied().flatten();
            values().for_each(|value| *counts.entry(ValueKind::of(value, &graph.settings)).or_default() += 1);
            let (kind, many, choices) = said.map_or_else(
                || {
                    let most = counts.iter().max_by_key(|(kind, n)| (**n, Reverse(**kind)));
                    let many = blocks.iter().any(|values| values.len() > 1);
                    (most.map_or(ValueKind::Unknown, |(kind, _)| *kind), many, vec![])
                },
                |said| declared(&said.value),
            );
            let wrong = match kind {
                ValueKind::Text | ValueKind::Unknown => 0,
                ValueKind::Choice => values().filter(|value| !choices.contains(value)).count(),
                _ => counts.iter().filter(|(this, _)| **this != kind).map(|(_, n)| n).sum(),
            };
            PropertyKind { name: name.clone(), kind, declared: said.is_some(), many, wrong, choices }
        };
        all.into_iter().map(one).collect()
    }
}
